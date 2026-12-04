use super::*;

#[test]
fn an_empty_value_means_no_store_link() {
    assert!(install_url("").unwrap().is_none());
}

#[test]
fn only_https_listings_on_known_extension_stores_are_accepted() {
    for value in [
        "https://chromewebstore.google.com/detail/vgc-analyzer/abcdefghijklmnopabcdefghijklmnop",
        "https://addons.mozilla.org/en-US/firefox/addon/vgc-analyzer/",
        "https://microsoftedge.microsoft.com/addons/detail/vgc-analyzer/abcdefghijklmnop",
    ] {
        assert!(install_url(value).unwrap().is_some(), "{value}");
    }
}

#[test]
fn other_hosts_schemes_credentials_and_decorations_are_rejected() {
    let too_long = format!(
        "https://chromewebstore.google.com/detail/{}",
        "a".repeat(2048)
    );
    for value in [
        "https://evil.invalid/detail/x",
        "http://chromewebstore.google.com/detail/x",
        "https://user@chromewebstore.google.com/detail/x",
        "https://chromewebstore.google.com:8443/detail/x",
        "https://chromewebstore.google.com/detail/x?secret=value",
        "https://chromewebstore.google.com/detail/x#fragment",
        "https://chromewebstore.google.com/",
        "https://chromewebstore.google.com/detail//x",
        "https://chromewebstore.google.com/detail/x%2fy",
        "https://chromewebstore.google.com.evil.invalid/detail/x",
        "javascript:alert(1)",
        "not a url",
        too_long.as_str(),
    ] {
        assert!(install_url(value).is_err(), "{value}");
    }
}
