use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenerState {
    Starting,
    Listening { port: u16 },
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedExtension {
    pub id: i64,
    pub name: String,
    pub origin: String,
    pub last_seen_seconds_ago: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureOverview {
    pub paused: bool,
    pub listener: ListenerState,
    pub pairing: Option<PairingOffer>,
    pub extensions: Vec<ConnectedExtension>,
    pub received: u32,
    pub duplicates: u32,
    pub last_error: Option<CaptureFailure>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureFailure {
    InvalidReplay,
    Storage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingOffer {
    pub code: String,
    pub expires: Instant,
}
