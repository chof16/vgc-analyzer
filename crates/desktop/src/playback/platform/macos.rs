use super::*;

pub(super) struct MacOsFactory;

impl WebViewFactory for MacOsFactory {
    fn url(&self) -> &'static str {
        "replay://localhost/player/index.html"
    }

    fn create(
        &self,
        config: Configuration,
        window: &gpui::Window,
        _: &gpui::App,
    ) -> anyhow::Result<Creation> {
        // The shared incognito policy selects WKWebsiteDataStore.nonPersistent.
        let view = config
            .builder(wry::WebViewBuilder::new())
            .build_as_child(window)?;
        Ok(Creation::Ready(Surface {
            view,
            _context: None,
        }))
    }
}
