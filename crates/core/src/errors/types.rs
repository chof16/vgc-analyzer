use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidInput,
    LimitExceeded,
    Unsupported,
    Cancelled,
    Network,
    Inaccessible,
    RateLimited,
    Persistence,
    Busy,
    Conflict,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AppError {}

pub fn error(code: ErrorCode) -> AppError {
    let message = match code {
        ErrorCode::InvalidInput => "The replay input is malformed or incomplete.",
        ErrorCode::LimitExceeded => "The input exceeds the supported size or structure limits.",
        ErrorCode::Unsupported => "This replay representation is not supported.",
        ErrorCode::Cancelled => "Import cancelled; no new records were saved.",
        ErrorCode::Network => "Download failed or timed out. Retry when connected.",
        ErrorCode::Inaccessible => {
            "Replay unavailable, deleted or access denied. Try a local export."
        }
        ErrorCode::RateLimited => "The replay provider is busy. Retry later.",
        ErrorCode::Persistence => "Local storage could not complete the operation.",
        ErrorCode::Busy => "Another import is active. Finish or cancel it first.",
        ErrorCode::Conflict => {
            "This source has changed. The saved battle was preserved for review."
        }
    };
    AppError {
        code,
        message: message.into(),
    }
}
