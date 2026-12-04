use super::{
    contracts::PairingOffer,
    signing::{Key, pairing_key},
};
use rand::Rng;
use std::time::{Duration, Instant};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_LENGTH: usize = 20;
const GROUP_LENGTH: usize = 4;

pub(super) const PAIRING_TTL: Duration = Duration::from_secs(120);

struct Window {
    canonical: String,
    key: Key,
    offer: PairingOffer,
}

#[derive(Default)]
pub(super) struct Pairing {
    window: Option<Window>,
}

impl Pairing {
    pub(super) fn begin(&mut self, port: u16, ttl: Duration, now: Instant) -> PairingOffer {
        let characters: String = (0..CODE_LENGTH)
            .map(|_| ALPHABET[rand::rng().random_range(0..ALPHABET.len())] as char)
            .collect();
        let groups: Vec<&str> = (0..CODE_LENGTH)
            .step_by(GROUP_LENGTH)
            .map(|start| &characters[start..start + GROUP_LENGTH])
            .collect();
        let offer = PairingOffer {
            code: format!("{port}-{}", groups.join("-")),
            expires: now + ttl,
        };
        self.window = Some(Window {
            canonical: format!("{port}{characters}"),
            key: pairing_key(&format!("{port}-{characters}")),
            offer: offer.clone(),
        });
        offer
    }

    pub(super) fn cancel(&mut self) {
        self.window = None;
    }

    pub(super) fn signing_key(&self) -> Option<Key> {
        self.window.as_ref().map(|window| window.key)
    }

    pub(super) fn accept(&mut self, submitted: &str, now: Instant) -> bool {
        let Some(window) = &self.window else {
            return false;
        };
        let matches = same_bytes(
            canonicalize(submitted).as_bytes(),
            window.canonical.as_bytes(),
        );
        let expired = now >= window.offer.expires;
        if matches || expired {
            self.window = None;
        }
        matches && !expired
    }

    pub(super) fn view(&mut self, now: Instant) -> Option<PairingOffer> {
        let offer = &self.window.as_ref()?.offer;
        if now < offer.expires {
            return Some(offer.clone());
        }
        self.window = None;
        None
    }
}

fn canonicalize(submitted: &str) -> String {
    submitted
        .chars()
        .filter(|character| !matches!(character, '-' | ' '))
        .map(|character| match character.to_ascii_uppercase() {
            'I' | 'L' => '1',
            'O' => '0',
            other => other,
        })
        .collect()
}

fn same_bytes(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0u8, |difference, (a, b)| difference | (a ^ b))
            == 0
}

#[cfg(test)]
#[path = "pairing_tests.rs"]
mod tests;
