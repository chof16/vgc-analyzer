use std::{
    io::Read,
    net::{IpAddr, SocketAddr, ToSocketAddrs},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use url::Url;

use vgc_core::{AppError, ErrorCode, MAX_BYTES, error};

const HOST: &str = "replay.pokemonshowdown.com";

pub fn replay_url(input: &str) -> Result<Url, AppError> {
    if input.len() > 2048 || input.contains("/../") || input.contains("/./") || input.contains('%')
    {
        return Err(error(ErrorCode::InvalidInput));
    }
    let mut url = Url::parse(input).map_err(|_| error(ErrorCode::InvalidInput))?;
    if url.scheme() != "https"
        || url.host_str() != Some(HOST)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url
            .query()
            .is_some_and(|perspective| !matches!(perspective, "p1" | "p2"))
        || url.fragment().is_some()
    {
        return Err(error(ErrorCode::InvalidInput));
    }
    url.set_query(None);
    let id = url
        .path()
        .trim_start_matches('/')
        .strip_suffix(".json")
        .unwrap_or(url.path().trim_start_matches('/'));
    if id.len() < 5
        || id.len() > 256
        || !id.contains('-')
        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err(error(ErrorCode::InvalidInput));
    }
    let path = format!("/{id}.json");
    url.set_path(&path);
    Ok(url)
}

fn public_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_multicast()
                || ip.is_broadcast()
                || a == 0
                || a >= 240
                || a == 127
                || (a == 100 && (64..=127).contains(&b))
                || (a == 192 && b == 0)
                || (a == 192 && b == 88 && c == 99)
                || (a == 198 && (b == 18 || b == 19 || (b == 51 && c == 100)))
                || (a == 203 && b == 0 && c == 113))
        }
        IpAddr::V6(ip) => {
            let s = ip.segments();
            // Only global unicast; reject special-purpose 2001::/23 and documentation ranges.
            (s[0] & 0xe000) == 0x2000
                && !(s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8))
                && !(s[0] == 0x3fff && s[1] < 0x1000)
        }
    }
}

pub fn bounded_read(
    mut input: impl Read,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize),
) -> Result<Vec<u8>, AppError> {
    bounded_read_limit(&mut input, cancel, &mut progress, MAX_BYTES)
}

pub(crate) fn bounded_read_limit(
    mut input: impl Read,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize),
    max: usize,
) -> Result<Vec<u8>, AppError> {
    let mut bytes = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(error(ErrorCode::Cancelled));
        }
        let count = input
            .read(&mut buffer)
            .map_err(|_| error(ErrorCode::Network))?;
        if count == 0 {
            break;
        }
        if bytes.len() + count > max {
            return Err(error(ErrorCode::LimitExceeded));
        }
        bytes.extend_from_slice(&buffer[..count]);
        progress(bytes.len());
    }
    Ok(bytes)
}

pub fn download(
    input: &str,
    cancel: Arc<AtomicBool>,
    progress: impl FnMut(usize),
) -> Result<Vec<u8>, AppError> {
    let url = replay_url(input)?;
    download_validated(url, HOST, "application/json", MAX_BYTES, cancel, progress)
}

pub(crate) fn download_validated(
    url: Url,
    host: &'static str,
    accept: &'static str,
    max: usize,
    cancel: Arc<AtomicBool>,
    progress: impl FnMut(usize),
) -> Result<Vec<u8>, AppError> {
    if cancel.load(Ordering::SeqCst) {
        return Err(error(ErrorCode::Cancelled));
    }
    // Resolve once, verify every answer, then pin those addresses for the TLS connection.
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = tx.send((host, 443).to_socket_addrs().map(|x| x.collect::<Vec<_>>()));
    });
    let addresses: Vec<SocketAddr> = rx
        .recv_timeout(Duration::from_secs(10))
        .map_err(|_| error(ErrorCode::Network))?
        .map_err(|_| error(ErrorCode::Network))?;
    if addresses.is_empty() || addresses.iter().any(|x| !public_address(x.ip())) {
        return Err(error(ErrorCode::Network));
    }
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .resolve_to_addrs(host, &addresses)
        .build()
        .map_err(|_| error(ErrorCode::Network))?;
    if cancel.load(Ordering::SeqCst) {
        return Err(error(ErrorCode::Cancelled));
    }
    let response = client
        .get(url)
        .header("Accept", accept)
        .header("Accept-Encoding", "identity")
        .send()
        .map_err(|_| error(ErrorCode::Network))?;
    match response.status().as_u16() {
        200 => {}
        401 | 403 | 404 | 410 => return Err(error(ErrorCode::Inaccessible)),
        429 => return Err(error(ErrorCode::RateLimited)),
        _ => return Err(error(ErrorCode::Network)),
    }
    if response.content_length().is_some_and(|n| n > max as u64) {
        return Err(error(ErrorCode::LimitExceeded));
    }
    if response
        .headers()
        .get("content-encoding")
        .is_some_and(|x| x != "identity")
    {
        return Err(error(ErrorCode::Unsupported));
    }
    bounded_read_limit(response, &cancel, progress, max)
}

#[cfg(test)]
#[path = "provider_tests.rs"]
mod tests;
