use super::{
    contracts::UpdateProgress,
    errors::failure,
    policy::{self, BINARY, CHECKSUMS_ASSET, CURRENT_VERSION, OWNER, Platform, REPOSITORY},
};
use reqwest::{Url, blocking::Client, redirect::Policy};
use self_update::{UpdateStrategy, backends::github::Update};
use std::{sync::Arc, time::Duration};
use vgc_core::{AppError, ErrorCode};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub(super) const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
pub(super) const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const MAX_REDIRECTS: usize = 3;
const ASSET_HOST_SUFFIX: &str = ".githubusercontent.com";

pub(super) fn allowed_destination(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|host| {
            host == "api.github.com"
                || host == "github.com"
                || host
                    .strip_suffix(ASSET_HOST_SUFFIX)
                    .is_some_and(|name| !name.is_empty() && !name.contains('.'))
        })
}

fn client(timeout: Duration) -> Result<Client, AppError> {
    Client::builder()
        .https_only(true)
        .no_proxy()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(timeout)
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECTS || !allowed_destination(attempt.url()) {
                attempt.error("redirect refused")
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|_| AppError {
            code: ErrorCode::Network,
            message: "The update connection could not be prepared.".into(),
        })
}

fn updater(
    timeout: Duration,
    configure: impl FnOnce(&mut self_update::backends::github::UpdateBuilder),
) -> Result<Update, AppError> {
    let platform = Platform::CURRENT;
    let mut builder = Update::configure();
    builder
        .repo_owner(OWNER)
        .repo_name(REPOSITORY)
        .bin_name(BINARY)
        .current_version(CURRENT_VERSION)
        .asset_identifier(platform.archive_suffix())
        .update_strategy(UpdateStrategy::Latest)
        .unattended()
        .checksum_from_asset(CHECKSUMS_ASSET)
        .verify_release_digest(true)
        .check_install_path_writable(true)
        .timeout(timeout)
        .retries(1)
        .request_header("User-Agent", format!("vgc-analyzer/{CURRENT_VERSION}"))
        .reqwest_client(client(timeout)?)
        .verify_archive(move |path| {
            policy::verify_archive(path, platform)
                .map_err(self_update::Error::archive_verification_rejected)
        })
        .verify_binary(move |path| {
            policy::verify_executable(path, platform)
                .map_err(self_update::Error::verification_rejected)
        });
    configure(&mut builder);
    builder.build().map_err(|error| failure(&error))
}

pub(super) struct LatestRelease {
    pub version: String,
    pub installable: bool,
}

pub(super) fn latest_release() -> Result<LatestRelease, AppError> {
    let releases = updater(CHECK_TIMEOUT, |_| {})?
        .get_latest_release()
        .map_err(|error| failure(&error))?;
    let release = releases
        .latest()
        .ok_or_else(|| failure(&self_update::Error::no_release_found()))?;
    let installable = release
        .asset_for(
            self_update::get_target(),
            Some(Platform::CURRENT.archive_suffix()),
        )
        .is_some()
        && release
            .assets()
            .iter()
            .any(|asset| asset.name() == CHECKSUMS_ASSET);
    Ok(LatestRelease {
        version: release.version().to_owned(),
        installable,
    })
}

pub(super) fn install(version: &str, progress: Arc<UpdateProgress>) -> Result<String, AppError> {
    let tag = format!("v{version}");
    let status = updater(DOWNLOAD_TIMEOUT, move |builder| {
        builder
            .release_tag(tag)
            .progress_callback(move |downloaded, total| progress.record(downloaded, total));
    })?
    .update()
    .map_err(|error| failure(&error))?;
    if status.is_updated() {
        Ok(status.version().to_owned())
    } else {
        Err(AppError {
            code: ErrorCode::Conflict,
            message: "This copy of VGC Analyzer is already up to date.".into(),
        })
    }
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;
