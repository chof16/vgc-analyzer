//! Compatibility adapter for GPUI 0.2.2's unimplemented Linux raw-window handle.
//! Wry requires an Xlib handle; discover only this process's single application
//! window and borrow it for child creation. No title, browser or other app content
//! is inspected. Missing/ambiguous handles are recoverable playback errors.

use super::*;

pub(super) struct LinuxFactory;

impl WebViewFactory for LinuxFactory {
    fn url(&self) -> &'static str {
        "replay://localhost/player/index.html"
    }

    fn create(
        &self,
        config: Configuration,
        window: &gpui::Window,
        _: &gpui::App,
    ) -> anyhow::Result<Creation> {
        let view = build(config.builder(wry::WebViewBuilder::new()), window)?;
        Ok(Creation::Ready(Surface {
            view,
            _context: None,
        }))
    }
}

fn build(builder: wry::WebViewBuilder<'_>, window: &gpui::Window) -> anyhow::Result<wry::WebView> {
    use raw_window_handle::{HasWindowHandle, WindowHandle, XlibWindowHandle};
    use x11rb::{
        connection::Connection,
        protocol::xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt},
    };

    struct Parent<'a> {
        id: u32,
        _window: &'a gpui::Window,
    }
    impl HasWindowHandle for Parent<'_> {
        fn window_handle(&self) -> Result<WindowHandle<'_>, raw_window_handle::HandleError> {
            // SAFETY: `id` is the unique window owned by this process, verified
            // below. Its GPUI Window is borrowed through the synchronous child
            // constructor, and the Playback entity is owned by that window.
            Ok(unsafe { WindowHandle::borrow_raw(XlibWindowHandle::new(self.id.into()).into()) })
        }
    }

    let (connection, screen) = x11rb::connect(None)?;
    let root = connection.setup().roots[screen].root;
    let clients = connection
        .intern_atom(false, b"_NET_CLIENT_LIST")?
        .reply()?
        .atom;
    let pid_atom = connection.intern_atom(false, b"_NET_WM_PID")?.reply()?.atom;
    let list = connection
        .get_property(false, root, clients, AtomEnum::WINDOW, 0, 4096)?
        .reply()?;
    anyhow::ensure!(list.bytes_after == 0, "Window inventory exceeds limit");
    let mut owned = Vec::new();
    for id in list.value32().into_iter().flatten() {
        let Ok(reply) = connection
            .get_property(false, id, pid_atom, AtomEnum::CARDINAL, 0, 1)?
            .reply()
        else {
            continue;
        };
        if reply.value32().and_then(|mut values| values.next()) != Some(std::process::id()) {
            continue;
        }
        let class = connection
            .get_property(false, id, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 128)?
            .reply()?;
        if class.bytes_after == 0
            && class
                .value
                .split(|byte| *byte == 0)
                .filter(|part| !part.is_empty())
                .eq([APP_ID.as_bytes(), APP_ID.as_bytes()])
        {
            owned.push(id);
        }
    }
    anyhow::ensure!(
        owned.len() == 1,
        "Native replay parent unavailable or ambiguous"
    );
    let parent = owned[0];
    let before = connection.query_tree(parent)?.reply()?.children;
    let webview = builder.build_as_child(&Parent {
        id: parent,
        _window: window,
    })?;
    // Wry 0.57 briefly calls show_all while constructing its X11 container.
    // Hide again after construction, when Wry has installed its X11 state.
    // The builder's offscreen bounds keep that first mapping outside the app.
    webview.set_visible(false)?;
    if let Some(display) = gtk::gdk::Display::default() {
        display.sync();
    }
    let after = connection.query_tree(parent)?.reply()?.children;
    let created: Vec<_> = after
        .into_iter()
        .filter(|id| !before.contains(id))
        .collect();
    anyhow::ensure!(
        created.len() == 1,
        "Native replay child unavailable or ambiguous"
    );
    // The GPUI parent can use an ARGB visual. Wry initializes its child with
    // pixel 0 (transparent on ARGB), revealing windows underneath until WebKit
    // paints. Fill the owned child with opaque white before it is ever shown.
    // All bits set is white for both inherited 24-bit and 32-bit TrueColor.
    connection
        .change_window_attributes(
            created[0],
            &ChangeWindowAttributesAux::new().background_pixel(u32::MAX),
        )?
        .check()?;
    connection
        .clear_area(false, created[0], 0, 0, 0, 0)?
        .check()?;
    connection.flush()?;
    Ok(webview)
}
