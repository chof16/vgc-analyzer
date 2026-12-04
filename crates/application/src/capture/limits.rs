use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

pub(super) const REQUESTS_PER_WINDOW: usize = 60;
pub(super) const MAX_NONCES_PER_EXTENSION: usize = 256;
const WINDOW: Duration = Duration::from_secs(60);
const NONCE_RETENTION: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq, Eq)]
pub(super) enum NonceOutcome {
    Fresh,
    Replayed,
    Full,
}

#[derive(Default)]
pub(super) struct NonceCache {
    seen: HashMap<i64, VecDeque<(Instant, String)>>,
}

impl NonceCache {
    pub(super) fn accept(&mut self, extension: i64, nonce: &str, now: Instant) -> NonceOutcome {
        self.seen.retain(|_, nonces| {
            while nonces
                .front()
                .is_some_and(|(seen, _)| now.saturating_duration_since(*seen) > NONCE_RETENTION)
            {
                nonces.pop_front();
            }
            !nonces.is_empty()
        });
        let nonces = self.seen.entry(extension).or_default();
        if nonces.iter().any(|(_, seen)| seen == nonce) {
            return NonceOutcome::Replayed;
        }
        if nonces.len() >= MAX_NONCES_PER_EXTENSION {
            return NonceOutcome::Full;
        }
        nonces.push_back((now, nonce.to_string()));
        NonceOutcome::Fresh
    }
}

#[derive(Default)]
pub(super) struct RateLimiter {
    windows: HashMap<i64, VecDeque<Instant>>,
}

impl RateLimiter {
    pub(super) fn allow(&mut self, extension: i64, now: Instant) -> bool {
        let expired = |sent: &Instant| now.saturating_duration_since(*sent) >= WINDOW;
        self.windows
            .retain(|_, window| window.back().is_some_and(|newest| !expired(newest)));
        let window = self.windows.entry(extension).or_default();
        while window.front().is_some_and(expired) {
            window.pop_front();
        }
        if window.len() >= REQUESTS_PER_WINDOW {
            return false;
        }
        window.push_back(now);
        true
    }
}

#[cfg(test)]
#[path = "limits_tests.rs"]
mod tests;
