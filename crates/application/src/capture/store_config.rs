use url::Url;

const MAX_LENGTH: usize = 2048;
const MAX_SEGMENTS: usize = 8;
const STORE_HOSTS: [&str; 3] = [
    "chromewebstore.google.com",
    "addons.mozilla.org",
    "microsoftedge.microsoft.com",
];

pub fn install_url(value: &str) -> Result<Option<Url>, ()> {
    if value.is_empty() {
        return Ok(None);
    }
    if value.len() > MAX_LENGTH {
        return Err(());
    }
    let url = Url::parse(value).map_err(|_| ())?;
    if url.scheme() != "https"
        || !url
            .host_str()
            .is_some_and(|host| STORE_HOSTS.contains(&host))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(());
    }
    let segments: Vec<_> = url.path_segments().ok_or(())?.collect();
    let trailing_slash = segments.last() == Some(&"");
    let segments = if trailing_slash {
        &segments[..segments.len() - 1]
    } else {
        &segments[..]
    };
    if segments.is_empty()
        || segments.len() > MAX_SEGMENTS
        || segments.iter().any(|segment| {
            segment.is_empty()
                || !segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        })
    {
        return Err(());
    }
    Ok(Some(url))
}

#[cfg(test)]
#[path = "store_config_tests.rs"]
mod tests;
