use self_update::Error;
use vgc_core::{AppError, ErrorCode};

const UNCHANGED: &str = "Your current version is unchanged.";

pub(super) fn failure(error: &Error) -> AppError {
    let (code, message) = match error {
        Error::RateLimited { .. } => (
            ErrorCode::RateLimited,
            "GitHub is limiting requests right now. Try again later.".to_string(),
        ),
        Error::Unauthorized { .. } => (
            ErrorCode::Inaccessible,
            format!("GitHub refused the update request. {UNCHANGED}"),
        ),
        Error::NotFound { .. } | Error::NoReleaseFound { .. } => (
            ErrorCode::Inaccessible,
            "No published release with a download for this system was found.".to_string(),
        ),
        Error::Transport(_) | Error::HttpStatus { .. } => (
            ErrorCode::Network,
            "GitHub could not be reached. Check your connection and try again.".to_string(),
        ),
        Error::ChecksumMismatch { .. }
        | Error::ChecksumSourceInvalid { .. }
        | Error::VerificationRejected { .. }
        | Error::ArchiveVerificationRejected { .. }
        | Error::Zip(_)
        | Error::InvalidResponse { .. }
        | Error::Json(_)
        | Error::SemVer(_)
        | Error::MissingAssetField { .. } => (
            ErrorCode::Unsupported,
            format!("The download failed verification, so nothing was installed. {UNCHANGED}"),
        ),
        Error::InstallPathNotWritable { .. } => (
            ErrorCode::Inaccessible,
            "VGC Analyzer cannot replace itself in its current folder. Download the new version from the release page instead.".to_string(),
        ),
        _ => (
            ErrorCode::Network,
            format!("The update could not be completed. {UNCHANGED}"),
        ),
    };
    AppError { code, message }
}

#[cfg(test)]
#[path = "errors_tests.rs"]
mod tests;
