use super::contracts::*;
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    io::Read,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use vgc_core::{AppError, BattleSummary, ErrorCode, MAX_BYTES, PreparedBattle, error};

use vgc_persistence::Library;

struct Job {
    status: ImportStatus,
    records: Vec<PreparedBattle>,
    cancel: Arc<AtomicBool>,
}

pub struct Jobs {
    pub db: PathBuf,
    jobs: Mutex<HashMap<String, Job>>,
}

impl Jobs {
    pub fn new(db: PathBuf) -> Self {
        Self {
            db,
            jobs: Mutex::new(HashMap::new()),
        }
    }

    fn active(jobs: &HashMap<String, Job>) -> bool {
        jobs.values().any(|x| {
            !matches!(
                x.status.phase,
                Phase::Complete | Phase::Failed | Phase::Cancelled
            )
        })
    }

    pub fn busy(&self) -> bool {
        self.jobs.lock().map_or(true, |jobs| Self::active(&jobs))
    }

    pub fn begin(&self, phase: Phase) -> Result<(String, Arc<AtomicBool>), AppError> {
        let mut jobs = self.jobs.lock().map_err(|_| error(ErrorCode::Busy))?;
        if Self::active(&jobs) {
            return Err(error(ErrorCode::Busy));
        }
        // Only retain the latest job; terminal states remain visible until the next explicit import.
        jobs.clear();
        let id = uuid::Uuid::new_v4().to_string();
        let cancel = Arc::new(AtomicBool::new(false));
        jobs.insert(
            id.clone(),
            Job {
                status: ImportStatus {
                    id: id.clone(),
                    phase,
                    bytes: 0,
                    preview: vec![],
                    result: None,
                    error: None,
                },
                records: vec![],
                cancel: cancel.clone(),
            },
        );
        Ok((id, cancel))
    }

    pub fn status(&self, id: &str) -> Result<ImportStatus, AppError> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err(error(ErrorCode::InvalidInput));
        }
        self.jobs
            .lock()
            .map_err(|_| error(ErrorCode::Busy))?
            .get(id)
            .map(|x| x.status.clone())
            .ok_or_else(|| error(ErrorCode::InvalidInput))
    }

    pub fn progress(&self, id: &str, phase: Phase, bytes: usize) {
        if let Ok(mut jobs) = self.jobs.lock() {
            if let Some(job) = jobs.get_mut(id) {
                if !job.cancel.load(Ordering::SeqCst) {
                    job.status.phase = phase;
                    job.status.bytes = bytes.min(MAX_BYTES) as u32;
                }
            }
        }
    }

    pub fn finish_read(&self, id: &str, bytes: Result<Vec<u8>, AppError>, source: &str) {
        if let Ok(bytes) = &bytes {
            self.progress(id, Phase::Validating, bytes.len());
        }
        let result = bytes.and_then(|bytes| vgc_replay_parser::prepare(&bytes, source));
        if let Ok(mut jobs) = self.jobs.lock() {
            if let Some(job) = jobs.get_mut(id) {
                if job.cancel.load(Ordering::SeqCst) {
                    job.status.phase = Phase::Cancelled;
                    job.records.clear();
                    return;
                }
                match result {
                    Ok(records) => {
                        job.status.preview = records
                            .iter()
                            .map(|r| BattleSummary {
                                id: String::new(),
                                format: r.format.clone(),
                                p1: r.p1.clone(),
                                p2: r.p2.clone(),
                                outcome: r.outcome.clone(),
                                source: r.source.clone(),
                                imported_at: String::new(),
                                parser_version: vgc_core::PARSER_VERSION.into(),
                                warnings: r.warnings.clone(),
                                series: r.series.clone(),
                                acquisitions: vec![r.source.clone()],
                                preview: r.preview.clone(),
                            })
                            .collect();
                        job.records = records;
                        job.status.phase = Phase::Review;
                    }
                    Err(err) => {
                        job.status.phase = Phase::Failed;
                        job.status.error = Some(err);
                    }
                }
            }
        }
    }

    pub fn commit(self: &Arc<Self>, id: &str) -> Result<(), AppError> {
        let (records, cancel) = {
            let mut jobs = self.jobs.lock().map_err(|_| error(ErrorCode::Busy))?;
            let job = jobs
                .get_mut(id)
                .ok_or_else(|| error(ErrorCode::InvalidInput))?;
            if job.status.phase != Phase::Review {
                return Err(error(ErrorCode::InvalidInput));
            }
            job.status.phase = Phase::Saving;
            (std::mem::take(&mut job.records), job.cancel.clone())
        };
        let jobs = self.clone();
        let id = id.to_owned();
        std::thread::spawn(move || {
            let result = Library::open(&jobs.db)
                .and_then(|mut db| db.save(&records, || cancel.load(Ordering::SeqCst)));
            if let Ok(mut map) = jobs.jobs.lock() {
                if let Some(job) = map.get_mut(&id) {
                    match result {
                        Ok(result) => {
                            job.status.phase = Phase::Complete;
                            job.status.result = Some(result);
                        }
                        Err(err) => {
                            job.status.phase = if err.code == ErrorCode::Cancelled {
                                Phase::Cancelled
                            } else {
                                Phase::Failed
                            };
                            job.status.error = Some(err);
                        }
                    }
                }
            }
        });
        Ok(())
    }

    pub fn cancel(&self, id: &str) -> Result<(), AppError> {
        let mut jobs = self.jobs.lock().map_err(|_| error(ErrorCode::Busy))?;
        let job = jobs
            .get_mut(id)
            .ok_or_else(|| error(ErrorCode::InvalidInput))?;
        job.cancel.store(true, Ordering::SeqCst);
        if job.status.phase == Phase::Review {
            job.records.clear();
            job.status.phase = Phase::Cancelled;
        }
        Ok(())
    }
}

pub fn selected_file(
    path: PathBuf,
    cancel: &AtomicBool,
    progress: impl FnMut(usize),
) -> Result<Vec<u8>, AppError> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file: File = options
        .open(&path)
        .map_err(|_| error(ErrorCode::InvalidInput))?;
    let metadata = file
        .metadata()
        .map_err(|_| error(ErrorCode::InvalidInput))?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES as u64 {
        return Err(error(ErrorCode::LimitExceeded));
    }
    super::provider::bounded_read(file.take(MAX_BYTES as u64 + 1), cancel, progress)
}
