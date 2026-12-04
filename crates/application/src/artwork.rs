//! On-demand, validated artwork acquisition outside the replay renderer.
use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::AtomicBool,
        mpsc::{self, SyncSender, TrySendError},
    },
    time::{Duration, Instant, SystemTime},
};

use sha2::{Digest, Sha256};
use vgc_core::{AppError, ErrorCode, error};
use vgc_sprites::{Sprite, validation};

const HOST: &str = "raw.githubusercontent.com";
const REVISION: &str = "1b3b7c0a538dd2226ae08d0d2f8955125075bbd4";
const DISK_BUDGET: u64 = 256 * 1024 * 1024;
const RETRY: Duration = Duration::from_secs(60);
type Completion = Box<dyn FnOnce(Result<Vec<u8>, AppError>) + Send>;

struct Job {
    sprite: Sprite,
    complete: Completion,
}

/// A bounded worker pool. Requests never perform filesystem/network/validation
/// work on the caller's UI thread. Only catalog keys can select an asset.
pub struct ArtworkCache {
    sender: SyncSender<Job>,
}

struct Store {
    directory: PathBuf,
    stripes: [Mutex<()>; 64],
    writes: Mutex<()>,
    failed: Mutex<HashMap<&'static str, Instant>>,
}

impl ArtworkCache {
    pub fn new(directory: PathBuf) -> Arc<Self> {
        let (sender, receiver) = mpsc::sync_channel::<Job>(64);
        let receiver = Arc::new(Mutex::new(receiver));
        let store = Arc::new(Store::new(directory));
        for index in 0..4 {
            let receiver = receiver.clone();
            let store = store.clone();
            let _ = std::thread::Builder::new()
                .name(format!("artwork-{index}"))
                .spawn(move || {
                    loop {
                        let job = match receiver.lock().ok().and_then(|queue| queue.recv().ok()) {
                            Some(job) => job,
                            None => break,
                        };
                        let result = store.load(job.sprite, |sprite| {
                            let url = asset_url(sprite)?;
                            crate::imports::provider::download_validated(
                                url,
                                HOST,
                                "image/gif",
                                validation::MAX_BYTES,
                                Arc::new(AtomicBool::new(false)),
                                |_| {},
                            )
                        });
                        (job.complete)(result);
                    }
                });
        }
        Arc::new(Self { sender })
    }

    pub fn request(
        &self,
        key: &str,
        complete: impl FnOnce(Result<Vec<u8>, AppError>) + Send + 'static,
    ) {
        let Some(sprite) = vgc_sprites::get(key) else {
            complete(Err(error(ErrorCode::InvalidInput)));
            return;
        };
        let job = Job {
            sprite,
            complete: Box::new(complete),
        };
        if let Err(failure) = self.sender.try_send(job) {
            let (job, code) = match failure {
                TrySendError::Full(job) => (job, ErrorCode::Busy),
                TrySendError::Disconnected(job) => (job, ErrorCode::Persistence),
            };
            (job.complete)(Err(error(code)));
        }
    }
}

fn asset_url(sprite: Sprite) -> Result<url::Url, AppError> {
    url::Url::parse(&format!(
        "https://{HOST}/PokeAPI/sprites/{REVISION}/sprites/pokemon/other/showdown/{}",
        sprite.path
    ))
    .map_err(|_| error(ErrorCode::InvalidInput))
}

fn validate(sprite: Sprite, bytes: &[u8]) -> Result<(), AppError> {
    if bytes.len() > validation::MAX_BYTES
        || format!("{:x}", Sha256::digest(bytes)) != sprite.sha256
    {
        return Err(error(ErrorCode::InvalidInput));
    }
    let actual = validation::validate(bytes).map_err(|_| error(ErrorCode::InvalidInput))?;
    if (actual.width, actual.height, actual.frames) != (sprite.width, sprite.height, sprite.frames)
    {
        return Err(error(ErrorCode::InvalidInput));
    }
    Ok(())
}

fn ordinary(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    !metadata.file_type().is_symlink()
}

fn read_cached(path: &Path, sprite: Sprite) -> Result<Vec<u8>, AppError> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x00200000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = options
        .open(path)
        .map_err(|_| error(ErrorCode::Persistence))?;
    let metadata = file.metadata().map_err(|_| error(ErrorCode::Persistence))?;
    if !metadata.is_file()
        || !ordinary(&metadata)
        || metadata.len() == 0
        || metadata.len() > validation::MAX_BYTES as u64
    {
        return Err(error(ErrorCode::InvalidInput));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(validation::MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| error(ErrorCode::Persistence))?;
    validate(sprite, &bytes)?;
    Ok(bytes)
}

impl Store {
    fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            stripes: std::array::from_fn(|_| Mutex::new(())),
            writes: Mutex::new(()),
            failed: Mutex::new(HashMap::new()),
        }
    }

    fn directory(&self) -> Result<(), AppError> {
        match fs::create_dir(&self.directory) {
            Ok(()) => {}
            Err(failure) if failure.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(error(ErrorCode::Persistence)),
        }
        let metadata =
            fs::symlink_metadata(&self.directory).map_err(|_| error(ErrorCode::Persistence))?;
        if !metadata.is_dir() || !ordinary(&metadata) {
            return Err(error(ErrorCode::Persistence));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.directory, fs::Permissions::from_mode(0o700))
                .map_err(|_| error(ErrorCode::Persistence))?;
        }
        Ok(())
    }

    fn load(
        &self,
        sprite: Sprite,
        fetch: impl FnOnce(Sprite) -> Result<Vec<u8>, AppError>,
    ) -> Result<Vec<u8>, AppError> {
        let _key = self.stripes[usize::from(sprite.sha256.as_bytes()[0]) % 64]
            .lock()
            .map_err(|_| error(ErrorCode::Busy))?;
        self.directory()?;
        let path = self.directory.join(format!("{}.gif", sprite.sha256));
        if let Ok(bytes) = read_cached(&path, sprite) {
            return Ok(bytes);
        }
        if self
            .failed
            .lock()
            .map_err(|_| error(ErrorCode::Busy))?
            .get(sprite.path)
            .is_some_and(|when| when.elapsed() < RETRY)
        {
            return Err(error(ErrorCode::Network));
        }
        let result = (|| {
            let bytes = fetch(sprite)?;
            validate(sprite, &bytes)?;
            let _writes = self.writes.lock().map_err(|_| error(ErrorCode::Busy))?;
            self.prune(bytes.len() as u64, DISK_BUDGET)?;
            let temporary = self
                .directory
                .join(format!(".vgc-{}.tmp", uuid::Uuid::new_v4()));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
            }
            let saved = (|| {
                let mut file = options.open(&temporary)?;
                file.write_all(&bytes)?;
                file.sync_all()?;
                // The destination is an app-owned content-hash cache entry.
                if fs::symlink_metadata(&path).is_ok() {
                    fs::remove_file(&path)?;
                }
                fs::rename(&temporary, &path)
            })();
            if saved.is_err() {
                let _ = fs::remove_file(&temporary);
                return Err(error(ErrorCode::Persistence));
            }
            Ok(bytes)
        })();
        if let Ok(mut failed) = self.failed.lock() {
            failed.retain(|_, when| when.elapsed() < RETRY);
            if result.is_err() {
                failed.insert(sprite.path, Instant::now());
            }
        }
        result
    }

    fn prune(&self, incoming: u64, budget: u64) -> Result<(), AppError> {
        let mut total = 0u64;
        let mut candidates = Vec::new();
        for (count, entry) in fs::read_dir(&self.directory)
            .map_err(|_| error(ErrorCode::Persistence))?
            .enumerate()
        {
            if count >= 8192 {
                return Err(error(ErrorCode::LimitExceeded));
            }
            let entry = entry.map_err(|_| error(ErrorCode::Persistence))?;
            let metadata =
                fs::symlink_metadata(entry.path()).map_err(|_| error(ErrorCode::Persistence))?;
            if !metadata.is_file() || !ordinary(&metadata) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let owned = name.strip_suffix(".gif").is_some_and(|stem| {
                stem.len() == 64 && stem.bytes().all(|b| b.is_ascii_hexdigit())
            });
            let temporary = name.starts_with(".vgc-") && name.ends_with(".tmp");
            if !owned && !temporary {
                continue;
            }
            let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if temporary
                && modified
                    .elapsed()
                    .is_ok_and(|age| age > Duration::from_secs(3600))
            {
                let _ = fs::remove_file(entry.path());
                continue;
            }
            total = total
                .checked_add(metadata.len())
                .ok_or_else(|| error(ErrorCode::LimitExceeded))?;
            if owned {
                candidates.push((modified, entry.path(), metadata.len()));
            }
        }
        candidates.sort_by_key(|entry| entry.0);
        for (_, path, size) in candidates {
            if total.saturating_add(incoming) <= budget {
                break;
            }
            fs::remove_file(path).map_err(|_| error(ErrorCode::Persistence))?;
            total = total.saturating_sub(size);
        }
        if total.saturating_add(incoming) > budget {
            return Err(error(ErrorCode::LimitExceeded));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "artwork_tests.rs"]
mod tests;
