use super::*;

fn allowed(url: &str) -> bool {
    allowed_destination(&Url::parse(url).unwrap())
}

#[test]
fn only_github_api_and_asset_hosts_over_https_are_reachable() {
    for url in [
        "https://api.github.com/repos/chof16/vgc-analyzer/releases/latest",
        "https://github.com/chof16/vgc-analyzer/releases/download/v1.0.0/SHA256SUMS",
        "https://objects.githubusercontent.com/github-production-release-asset/1",
        "https://release-assets.githubusercontent.com/github-production-release-asset/1",
    ] {
        assert!(allowed(url), "{url}");
    }
    for url in [
        "http://api.github.com/repos",
        "https://api.github.com:8443/repos",
        "https://user:pass@api.github.com/repos",
        "https://githubusercontent.com/asset",
        "https://evil.example.com/asset",
        "https://api.github.com.evil.example/asset",
        "https://a.b.githubusercontent.com/asset",
        "https://objects.githubusercontent.com.evil.example/asset",
        "https://127.0.0.1/asset",
    ] {
        assert!(!allowed(url), "{url}");
    }
}

#[test]
fn the_updater_builds_without_network_access() {
    assert!(updater(CHECK_TIMEOUT, |_| {}).is_ok());
    assert!(
        updater(DOWNLOAD_TIMEOUT, |builder| {
            builder.release_tag("v999.0.0");
        })
        .is_ok()
    );
}
