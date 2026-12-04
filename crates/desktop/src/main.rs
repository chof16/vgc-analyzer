#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod assets;
mod features;
mod playback;
mod ui;
mod workspace;

use gpui::{
    AppContext, Application, Bounds, Context, Entity, Render, Subscription, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, size,
};
use gpui_component::{Root, Theme, ThemeMode};
use std::sync::Arc;

/// Render overlays outside the workspace's own mutable render borrow. Dialog
/// builders can then read live workspace state safely, including save failures.
struct Shell {
    workspace: Entity<workspace::Workspace>,
    _subscription: Subscription,
}
impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(self.workspace.clone())
            .children(Root::render_dialog_layer(window, cx))
    }
}

#[cfg(target_os = "windows")]
fn draw_replay_surface_above_gpui() {
    unsafe { std::env::set_var("GPUI_DISABLE_DIRECT_COMPOSITION", "1") };
}

fn main() -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    draw_replay_surface_above_gpui();
    #[cfg(target_os = "linux")]
    {
        // Wry child windows require X11. A Wayland desktop uses its XWayland
        // connection for this process only; no global/session environment changes.
        if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|s| !s.is_empty())
            && std::env::var_os("DISPLAY").is_some_and(|s| !s.is_empty())
        {
            use std::os::unix::process::CommandExt;
            return Err(std::process::Command::new(std::env::current_exe()?)
                .args(std::env::args_os().skip(1))
                .env_remove("WAYLAND_DISPLAY")
                .env("GDK_BACKEND", "x11")
                .exec()
                .into());
        }
        let _ = gtk::init();
    }
    let mut args = std::env::args_os().skip(1);
    let (directory, isolated) = match args.next() {
        None => (vgc_application::app_directory()?, false),
        Some(flag) if flag == "--data-dir" => {
            let directory = std::path::PathBuf::from(
                args.next()
                    .ok_or_else(|| anyhow::anyhow!("Missing isolated data directory"))?,
            );
            if !directory.is_absolute() || args.next().is_some() {
                anyhow::bail!("Use --data-dir with one absolute isolated directory");
            }
            (directory, true)
        }
        _ => anyhow::bail!("Unsupported launch option"),
    };
    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(4)
            .enable_all()
            .build()?,
    );
    Application::new()
        .with_assets(assets::Assets)
        .run(move |cx| {
            gpui_component::init(cx);
            Theme::change(ThemeMode::Light, None, cx);
            let theme = Theme::global_mut(cx);
            ui::palette::apply(theme);
            theme.font_size = px(16.);
            theme.font_family = if cfg!(target_os = "linux") {
                "DejaVu Sans"
            } else if cfg!(windows) {
                "Segoe UI"
            } else {
                ".SystemUIFont"
            }
            .into();
            theme.shadow = false;
            #[cfg(target_os = "linux")]
            cx.spawn(async move |cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(16))
                        .await;
                    // Bound each pump so a busy embedded renderer cannot starve GPUI.
                    for _ in 0..32 {
                        if !gtk::events_pending() {
                            break;
                        }
                        gtk::main_iteration_do(false);
                    }
                }
            })
            .detach();
            // GPUI's X11 close callback still borrows its platform state. Quit on
            // the next event-loop turn, after that borrow has been released.
            cx.on_window_closed(|cx| {
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(1))
                        .await;
                    let _ = cx.update(|cx| {
                        if cx.windows().is_empty() {
                            cx.quit();
                        }
                    });
                })
                .detach();
            })
            .detach();
            let result = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                        None,
                        size(px(1360.), px(900.)),
                        cx,
                    ))),
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some("VGC Analyzer".into()),
                        ..Default::default()
                    }),
                    window_min_size: Some(size(px(640.), px(480.))),
                    app_id: Some(playback::APP_ID.into()),
                    ..Default::default()
                },
                |window, cx| {
                    let view = cx.new(|cx| {
                        workspace::Workspace::new(directory, isolated, runtime, window, cx)
                    });
                    let shell = cx.new(|cx| Shell {
                        _subscription: cx.observe(&view, |_, _, cx| cx.notify()),
                        workspace: view,
                    });
                    cx.new(|cx| Root::new(shell, window, cx))
                },
            );
            if result.is_err() {
                eprintln!("VGC Analyzer could not open its native window.");
                cx.quit();
            }
            cx.activate(true);
        });
    Ok(())
}
