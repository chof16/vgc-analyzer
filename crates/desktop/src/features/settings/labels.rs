use super::*;

pub(super) fn percent(downloaded: u64, total: Option<u64>) -> Option<f32> {
    total
        .filter(|total| *total > 0)
        .map(|total| (downloaded.min(total) as f64 * 100. / total as f64) as f32)
}

pub(super) fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_000_000.)
}

pub(super) fn download_status(version: &str, downloaded: u64, total: Option<u64>) -> String {
    match (percent(downloaded, total), total) {
        (Some(percent), Some(total)) => format!(
            "Downloading VGC Analyzer {version}… {percent:.0}% of {}",
            megabytes(total)
        ),
        _ if downloaded > 0 => format!(
            "Downloading VGC Analyzer {version}… {}",
            megabytes(downloaded)
        ),
        _ => format!("Downloading VGC Analyzer {version}…"),
    }
}

pub(super) fn manual_reason(reason: ManualReason) -> &'static str {
    match reason {
        ManualReason::TestLibrary => {
            "This is a test run with its own library, so it never replaces the installed app. New versions open the release page."
        }
        ManualReason::DevelopmentBuild => {
            "This is a development build, so it never replaces itself. New versions open the release page."
        }
        ManualReason::UnknownLocation => {
            "VGC Analyzer could not find its own program file, so new versions open the release page."
        }
    }
}

#[cfg(test)]
#[path = "labels_tests.rs"]
mod tests;
