//! Compile-time replay factory. Presentation policy is shared; native parent
//! handles, initialization scheduling and browser data belong to each OS.
use super::{Message, renderer_builder};

pub(crate) const APP_ID: &str = "local.vgc.analyzer";

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

pub(super) struct Configuration {
    pub sender: async_channel::Sender<Message>,
    pub artwork: Option<std::sync::Arc<vgc_application::ArtworkCache>>,
}

impl Configuration {
    fn builder(self, builder: wry::WebViewBuilder<'_>) -> wry::WebViewBuilder<'_> {
        renderer_builder(builder, self.sender, self.artwork)
    }
}

// Drop the webview before its context and owned browser directory. The latter
// never points at an installed browser profile or the executable directory.
pub(super) struct Surface {
    view: wry::WebView,
    _context: Option<wry::WebContext>,
    #[cfg(target_os = "windows")]
    _profile: tempfile::TempDir,
}

impl std::ops::Deref for Surface {
    type Target = wry::WebView;
    fn deref(&self) -> &Self::Target {
        &self.view
    }
}

pub(super) enum Creation {
    #[cfg(not(target_os = "windows"))]
    Ready(Surface),
    #[cfg(target_os = "windows")]
    Pending(gpui::Task<anyhow::Result<Surface>>),
}

pub(super) trait WebViewFactory {
    fn url(&self) -> &'static str;
    fn create(
        &self,
        config: Configuration,
        window: &gpui::Window,
        cx: &gpui::App,
    ) -> anyhow::Result<Creation>;
}

#[cfg(target_os = "linux")]
pub(super) fn for_current_os() -> impl WebViewFactory {
    linux::LinuxFactory
}

#[cfg(target_os = "macos")]
pub(super) fn for_current_os() -> impl WebViewFactory {
    macos::MacOsFactory
}

#[cfg(target_os = "windows")]
pub(super) fn for_current_os() -> impl WebViewFactory {
    windows::WindowsFactory
}
