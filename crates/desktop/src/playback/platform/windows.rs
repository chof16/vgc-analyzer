use super::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use std::num::NonZeroIsize;
use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;

pub(super) struct WindowsFactory;

struct Parent(NonZeroIsize);

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, raw_window_handle::HandleError> {
        // Windows may process a close while WebView2 is initializing. Do not
        // hand an already destroyed parent to Wry or install its completed view.
        if unsafe { IsWindow(self.0.get() as _) } == 0 {
            return Err(raw_window_handle::HandleError::Unavailable);
        }
        // SAFETY: this is GPUI's owned HWND, captured on the UI thread. Creation
        // and all use stay on that thread; the OS validates the handle above.
        Ok(unsafe { WindowHandle::borrow_raw(Win32WindowHandle::new(self.0).into()) })
    }
}

impl WebViewFactory for WindowsFactory {
    fn url(&self) -> &'static str {
        "http://replay.localhost/player/index.html"
    }

    fn create(
        &self,
        config: Configuration,
        window: &gpui::Window,
        cx: &gpui::App,
    ) -> anyhow::Result<Creation> {
        let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window)?.as_raw()
        else {
            anyhow::bail!("Windows replay parent is unavailable");
        };
        let parent = Parent(handle.hwnd);
        // Wry synchronously pumps Windows messages while awaiting WebView2's
        // environment/controller. Doing this in a GPUI update re-enters the
        // borrowed App/Window and can abort inside a native callback. Spawn
        // directly on the foreground executor, outside every GPUI update.
        let task = cx.foreground_executor().spawn(async move {
            parent.window_handle()?;
            let profile = tempfile::Builder::new().prefix("vgc-replay-").tempdir()?;
            let mut context = wry::WebContext::new(Some(profile.path().to_path_buf()));
            let view = config
                .builder(wry::WebViewBuilder::new_with_web_context(&mut context))
                .build_as_child(&parent)?;
            parent.window_handle()?;
            Ok(Surface {
                view,
                _context: Some(context),
                _profile: profile,
            })
        });
        Ok(Creation::Pending(task))
    }
}
