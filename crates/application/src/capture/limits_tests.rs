use super::*;

#[test]
fn the_sixty_first_request_in_a_minute_is_refused_and_the_window_slides() {
    let mut limiter = RateLimiter::default();
    let start = Instant::now();
    for _ in 0..REQUESTS_PER_WINDOW {
        assert!(limiter.allow(1, start));
    }
    assert!(!limiter.allow(1, start + Duration::from_secs(59)));
    assert!(limiter.allow(1, start + Duration::from_secs(60)));
}

#[test]
fn a_nonce_is_fresh_once_per_extension() {
    let mut cache = NonceCache::default();
    let now = Instant::now();
    assert_eq!(cache.accept(1, "nonce-a", now), NonceOutcome::Fresh);
    assert_eq!(cache.accept(1, "nonce-a", now), NonceOutcome::Replayed);
    assert_eq!(cache.accept(1, "nonce-b", now), NonceOutcome::Fresh);
    assert_eq!(cache.accept(2, "nonce-a", now), NonceOutcome::Fresh);
}

#[test]
fn nonces_are_remembered_for_two_minutes_and_then_pruned() {
    let mut cache = NonceCache::default();
    let start = Instant::now();
    assert_eq!(cache.accept(1, "old", start), NonceOutcome::Fresh);
    assert_eq!(
        cache.accept(1, "old", start + NONCE_RETENTION),
        NonceOutcome::Replayed
    );
    assert_eq!(
        cache.accept(1, "other", start + NONCE_RETENTION + Duration::from_secs(1)),
        NonceOutcome::Fresh
    );
    assert_eq!(cache.seen[&1].len(), 1);
    assert_eq!(
        cache.accept(2, "unrelated", start + NONCE_RETENTION * 3),
        NonceOutcome::Fresh
    );
    assert_eq!(cache.seen.len(), 1);
}

#[test]
fn the_nonce_cache_is_bounded_per_extension() {
    let mut cache = NonceCache::default();
    let now = Instant::now();
    for index in 0..MAX_NONCES_PER_EXTENSION {
        assert_eq!(
            cache.accept(1, &format!("nonce-{index}"), now),
            NonceOutcome::Fresh
        );
    }
    assert_eq!(cache.accept(1, "one-too-many", now), NonceOutcome::Full);
    assert_eq!(cache.accept(1, "nonce-0", now), NonceOutcome::Replayed);
    assert_eq!(cache.seen[&1].len(), MAX_NONCES_PER_EXTENSION);
    assert_eq!(cache.accept(2, "one-too-many", now), NonceOutcome::Fresh);
    let later = now + NONCE_RETENTION + Duration::from_secs(1);
    assert_eq!(cache.accept(1, "one-too-many", later), NonceOutcome::Fresh);
}

#[test]
fn each_extension_has_its_own_budget_and_idle_extensions_are_forgotten() {
    let mut limiter = RateLimiter::default();
    let now = Instant::now();
    for _ in 0..REQUESTS_PER_WINDOW {
        assert!(limiter.allow(1, now));
    }
    assert!(!limiter.allow(1, now));
    assert!(limiter.allow(2, now));
    assert_eq!(limiter.windows.len(), 2);
    assert!(limiter.allow(3, now + WINDOW));
    assert_eq!(limiter.windows.len(), 1);
}
