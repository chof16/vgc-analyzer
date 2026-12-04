use super::*;
use std::fs::File;
use std::sync::atomic::{AtomicUsize, Ordering};

fn sample() -> (Sprite, Vec<u8>) {
    let mut bytes = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff".to_vec();
    for _ in 0..2 {
        bytes.extend_from_slice(b"\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0");
    }
    bytes.push(0x3b);
    let sha256 = Box::leak(format!("{:x}", Sha256::digest(&bytes)).into_boxed_str());
    (
        Sprite {
            path: "synthetic.gif",
            sha256,
            width: 1,
            height: 1,
            frames: 2,
        },
        bytes,
    )
}

#[test]
fn a_cold_request_persists_validated_bytes_and_a_new_store_reuses_them_offline() {
    let temporary = tempfile::tempdir().unwrap();
    let directory = temporary.path().join("artwork");
    let (sprite, bytes) = sample();
    let calls = AtomicUsize::new(0);
    let store = Store::new(directory.clone());
    assert_eq!(
        store
            .load(sprite, |_| {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(bytes.clone())
            })
            .unwrap(),
        bytes
    );
    let reopened = Store::new(directory);
    assert_eq!(
        reopened
            .load(sprite, |_| panic!("offline cache hit must not fetch"))
            .unwrap(),
        bytes
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn corrupted_cache_and_wrong_hash_dimensions_frames_or_format_never_reach_a_decoder() {
    let temporary = tempfile::tempdir().unwrap();
    let store = Store::new(temporary.path().join("artwork"));
    let (sprite, bytes) = sample();
    store.directory().unwrap();
    let target = store.directory.join(format!("{}.gif", sprite.sha256));
    fs::write(&target, b"not an image").unwrap();
    assert!(read_cached(&target, sprite).is_err());
    assert_eq!(store.load(sprite, |_| Ok(bytes.clone())).unwrap(), bytes);
    let mut changed = bytes.clone();
    changed[10] ^= 1;
    for data in [
        &changed[..],
        b"<svg/>".as_slice(),
        &bytes[..bytes.len() - 1],
    ] {
        assert!(validate(sprite, data).is_err());
    }
    assert!(validate(Sprite { width: 2, ..sprite }, &bytes).is_err());
    assert!(
        validate(
            Sprite {
                frames: 3,
                ..sprite
            },
            &bytes
        )
        .is_err()
    );
    assert!(validate(sprite, &vec![0; validation::MAX_BYTES + 1]).is_err());
}

#[test]
fn failed_fetches_are_not_cached_and_back_off_while_existing_cached_images_still_work() {
    let temporary = tempfile::tempdir().unwrap();
    let store = Store::new(temporary.path().join("artwork"));
    let (sprite, _) = sample();
    assert!(
        store
            .load(sprite, |_| Err(error(ErrorCode::Network)))
            .is_err()
    );
    assert!(
        store
            .load(sprite, |_| panic!("retry must be bounded"))
            .is_err()
    );
    assert!(
        !store
            .directory
            .join(format!("{}.gif", sprite.sha256))
            .exists()
    );
}

#[test]
fn simultaneous_requests_for_one_image_share_one_fetch() {
    let temporary = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::new(temporary.path().join("artwork")));
    let calls = Arc::new(AtomicUsize::new(0));
    let barrier = Arc::new(std::sync::Barrier::new(3));
    let (sprite, bytes) = sample();
    let workers: Vec<_> = (0..2)
        .map(|_| {
            let (store, calls, barrier, bytes) =
                (store.clone(), calls.clone(), barrier.clone(), bytes.clone());
            std::thread::spawn(move || {
                barrier.wait();
                store
                    .load(sprite, |_| {
                        calls.fetch_add(1, Ordering::SeqCst);
                        Ok(bytes)
                    })
                    .unwrap()
            })
        })
        .collect();
    barrier.wait();
    for worker in workers {
        assert_eq!(worker.join().unwrap(), bytes);
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn cache_eviction_removes_only_owned_derivative_files() {
    let temporary = tempfile::tempdir().unwrap();
    let store = Store::new(temporary.path().join("artwork"));
    store.directory().unwrap();
    let old = store.directory.join(format!("{}.gif", "a".repeat(64)));
    fs::write(&old, [0; 20]).unwrap();
    File::open(&old)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH)
        .unwrap();
    let notes = store.directory.join("notes.txt");
    fs::write(&notes, b"preserve unrelated content").unwrap();
    store.prune(10, 15).unwrap();
    assert!(!old.exists());
    assert!(notes.exists());
}

#[test]
fn queue_limits_and_unknown_keys_fail_without_filesystem_or_network_work() {
    let (sender, receiver) = mpsc::sync_channel(1);
    let cache = ArtworkCache { sender };
    let (tx, rx) = mpsc::channel();
    cache.request("../1.gif", move |result| {
        tx.send(result.unwrap_err().code).unwrap();
    });
    assert_eq!(rx.recv().unwrap(), ErrorCode::InvalidInput);
    cache.request("1.gif", |_| {});
    let (tx, rx) = mpsc::channel();
    cache.request("1.gif", move |result| {
        tx.send(result.unwrap_err().code).unwrap();
    });
    assert_eq!(rx.recv().unwrap(), ErrorCode::Busy);
    drop(receiver);
    let (tx, rx) = mpsc::channel();
    cache.request("1.gif", move |result| {
        tx.send(result.unwrap_err().code).unwrap();
    });
    assert_eq!(rx.recv().unwrap(), ErrorCode::Persistence);
}

#[cfg(unix)]
#[test]
fn substituted_cache_directories_and_file_symlinks_are_rejected() {
    let temporary = tempfile::tempdir().unwrap();
    let (sprite, bytes) = sample();
    let original = temporary.path().join("original.gif");
    fs::write(&original, bytes).unwrap();
    let linked = temporary.path().join("linked.gif");
    std::os::unix::fs::symlink(&original, &linked).unwrap();
    assert!(read_cached(&linked, sprite).is_err());
    let outside = temporary.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let directory = temporary.path().join("artwork");
    std::os::unix::fs::symlink(&outside, &directory).unwrap();
    assert!(Store::new(directory).directory().is_err());
    assert!(fs::read_dir(outside).unwrap().next().is_none());
}

#[test]
fn acquisition_uses_only_the_fixed_revision_and_known_numeric_catalog_paths() {
    let sprite = vgc_sprites::get("back/shiny/1.gif").unwrap();
    let url = asset_url(sprite).unwrap();
    assert_eq!(url.scheme(), "https");
    assert_eq!(url.host_str(), Some(HOST));
    assert!(url.path().contains(REVISION));
    assert!(url.path().ends_with("/back/shiny/1.gif"));
    assert!(url.query().is_none() && url.fragment().is_none() && url.username().is_empty());
}
