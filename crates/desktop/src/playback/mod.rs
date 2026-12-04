mod contracts;
mod platform;
use contracts::*;
use gpui::{prelude::*, *};
pub(crate) use platform::APP_ID;
use platform::WebViewFactory;

use gpui_component::{
    button::ButtonVariants,
    input::{Input, InputState},
    *,
};

use std::{
    borrow::Cow,
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(rust_embed::Embed)]
#[folder = "../../public/player/"]
struct PlayerAssets;

#[derive(rust_embed::Embed)]
#[folder = "../../public/showdown/"]
pub(crate) struct ShowdownAssets;

static REVIEWED_SHOWDOWN_PATHS: &[&str] = include!(concat!(env!("OUT_DIR"), "/showdown-paths.rs"));

pub(crate) fn reviewed_showdown_asset(path: &str) -> bool {
    REVIEWED_SHOWDOWN_PATHS.binary_search(&path).is_ok()
}

fn resource(path: &str) -> Option<(Cow<'static, [u8]>, &'static str)> {
    if path.contains("..") || path.contains('%') || path.len() > 256 {
        return None;
    }
    if path.strip_prefix('/') == Some(vgc_sprites::CATALOG_PATH) {
        return Some((
            Cow::Borrowed(vgc_sprites::browser_catalog()),
            "text/javascript; charset=utf-8",
        ));
    }
    if path.strip_prefix('/') == Some(vgc_sprites::ADAPTER_PATH) {
        return Some((
            Cow::Borrowed(vgc_sprites::browser_adapter()),
            "text/javascript; charset=utf-8",
        ));
    }
    let asset = if let Some(path) = path.strip_prefix("/player/") {
        PlayerAssets::get(path)
    } else if let Some(path) = path.strip_prefix("/showdown/") {
        if !reviewed_showdown_asset(path) {
            return None;
        }
        ShowdownAssets::get(path)
    } else {
        None
    }?;
    let mime = match path.rsplit('.').next()? {
        "js" => "text/javascript; charset=utf-8",
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "png" => "image/png",
        _ => return None,
    };
    Some((asset.data, mime))
}

fn decode(input: &str) -> Option<Message> {
    if input.len() > 65_536 || vgc_replay_parser::preflight(input.as_bytes(), true).is_err() {
        return None;
    }
    let message: Message = serde_json::from_str(input).ok()?;
    if message
        .session()
        .is_some_and(|session| session.len() != 36 || uuid::Uuid::parse_str(session).is_err())
    {
        return None;
    }
    let text =
        |s: &str, max: usize| s.len() <= max && !s.chars().any(|c| c.is_control() && c != '\n');
    let valid = match &message {
        Message::Ready {} | Message::FocusNative { .. } => true,
        Message::State { state, .. } => {
            state.total <= 2001
                && state.index <= state.total
                && state.total_turns <= 2000
                && state.turn <= state.total_turns
                && state.omitted <= 20_000
                && state.missing_artwork <= 100_000
                && text(&state.p1, 256)
                && text(&state.p2, 256)
                && text(&state.format, 256)
        }
        Message::Context { teams, series, .. } => {
            [&teams.p1, &teams.p2].iter().all(|team| {
                team.roster.len() <= 6
                    && team.roster.iter().all(|member| {
                        text(&member.species, 256)
                            && member.details.as_deref().is_none_or(|s| text(s, 8192))
                            && member.sprite.len() <= 256
                            && member
                                .sprite
                                .strip_prefix("/showdown/")
                                .is_some_and(|path| {
                                    path.starts_with("sprites/gen5/")
                                        && reviewed_showdown_asset(path)
                                })
                            && member
                                .item
                                .as_ref()
                                .is_none_or(|i| text(&i.name, 256) && i.icon < 768)
                    })
            }) && series.as_ref().is_none_or(|s| {
                (1..=99).contains(&s.game)
                    && [3, 5, 7, 9].contains(&s.best_of)
                    && s.p1_wins.is_none_or(|n| n <= 5)
                    && s.p2_wins.is_none_or(|n| n <= 5)
            })
        }
        Message::Error { reason, .. } => [
            "limits",
            "protocol",
            "text",
            "players",
            "turns",
            "team_sheet",
            "preview",
            "format",
            "engine",
        ]
        .contains(&reason.as_str()),
    };
    valid.then_some(message)
}

fn renderer_builder(
    builder: wry::WebViewBuilder<'_>,
    sender: async_channel::Sender<Message>,
    artwork: Option<std::sync::Arc<vgc_application::ArtworkCache>>,
) -> wry::WebViewBuilder<'_> {
    let host = platform::for_current_os().url();
    builder
        .with_url(host)
        .with_incognito(true)
        .with_devtools(false)
        .with_clipboard(false)
        .with_visible(false)
        .with_transparent(false)
        .with_background_color((255, 255, 255, 255))
        // Some native backends briefly map their child during construction,
        // even with visible=false. Keep that initialization outside the
        // parent's visible area until our own document has loaded.
        .with_bounds(wry::Rect {
            position: wry::dpi::LogicalPosition::new(-10_000., -10_000.).into(),
            size: wry::dpi::LogicalSize::new(1., 1.).into(),
        })
        .with_asynchronous_custom_protocol("replay".into(), move |_, request, responder| {
            let response = wry::http::Response::builder()
                .header("X-Content-Type-Options", "nosniff")
                .header("Cache-Control", "no-store");
            if request.method() != "GET" || request.uri().query().is_some() {
                responder.respond(response.status(403).body(Cow::Borrowed(&b""[..])).unwrap());
                return;
            }
            if let Some(key) = request
                .uri()
                .path()
                .strip_prefix("/sprites/")
                .filter(|key| vgc_sprites::get(key).is_some())
            {
                if let Some(artwork) = artwork.as_ref() {
                    artwork.request(key, move |result| {
                        let (status, bytes) = match result {
                            Ok(bytes) => (200, bytes),
                            Err(_) => (404, Vec::new()),
                        };
                        responder.respond(
                            wry::http::Response::builder()
                                .status(status)
                                .header("Content-Type", "image/gif")
                                .header("X-Content-Type-Options", "nosniff")
                                .header("Cache-Control", "no-store")
                                .body(Cow::Owned(bytes))
                                .unwrap(),
                        );
                    });
                    return;
                }
            }
            match resource(request.uri().path()) {
                Some((bytes, mime)) => {
                    responder.respond(response.header("Content-Type", mime).body(bytes).unwrap());
                }
                None => {
                    responder.respond(response.status(404).body(Cow::Borrowed(&b""[..])).unwrap())
                }
            }
        })
        .with_navigation_handler(move |url| url == host)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_drag_drop_handler(|_| true)
        .with_ipc_handler(move |request| {
            if let Some(message) = decode(request.body()) {
                let _ = sender.try_send(message);
            }
        })
}

type SurfaceBounds = Rc<Cell<Option<(i32, i32, u32, u32)>>>;

pub(crate) struct ReplayLayout {
    pub side_by_side: bool,
    pub player_width: f32,
    pub notes_width: f32,
    pub scene_height: f32,
}

/// Shared by the parent layout and native surface: size the player from its
/// actual column, rather than the entire window beside the notes panel.
pub(crate) fn replay_layout(window_width: f32, window_height: f32) -> ReplayLayout {
    let available = (window_width - 48.).max(1.);
    let side_by_side = window_width >= 1180.;
    let notes_width = if side_by_side {
        (available * 0.30).clamp(320., 380.)
    } else {
        available
    };
    let player_width = if side_by_side {
        available - notes_width - 24.
    } else {
        available
    };
    let natural_height = if player_width < 700. {
        player_width * 360. / 640. + 180.
    } else {
        let commentary_width = (player_width * 0.24).clamp(280., 360.);
        (player_width - commentary_width) * 360. / 640.
    };
    // Keep replay controls inside short/wide windows; preserve battlefield ratio.
    let scene_height = if side_by_side {
        natural_height.min((window_height - 280.).max(240.))
    } else if window_height < 620. {
        natural_height.min((window_height - 280.).max(190.))
    } else {
        natural_height
    };
    ReplayLayout {
        side_by_side,
        player_width,
        notes_width,
        scene_height,
    }
}

pub struct Playback {
    webview: Option<Rc<platform::Surface>>,
    initializing: bool,
    surface_bounds: SurfaceBounds,
    surface_visible: Rc<Cell<bool>>,
    log: Option<String>,
    session: String,
    document_ready: bool,
    renderer_failed: bool,
    active: bool,
    state: Option<State>,
    teams: Option<Teams>,
    series: Option<Series>,
    fallback_score: Option<vgc_core::SeriesScore>,
    failure: Option<String>,
    show_teams: bool,
    modal_open: bool,
    started: Instant,
    turn: Entity<InputState>,
    focus: FocusHandle,
}

impl Playback {
    pub fn new(
        log: String,
        fallback_score: Option<vgc_core::SeriesScore>,
        artwork: Option<std::sync::Arc<vgc_application::ArtworkCache>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let turn = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("0")
                .validate(|text, _| text.len() <= 4 && text.bytes().all(|b| b.is_ascii_digit()))
        });
        let mut view = Self {
            webview: None,
            initializing: false,
            surface_bounds: Rc::new(Cell::new(None)),
            surface_visible: Rc::new(Cell::new(false)),
            log: Some(log),
            session: uuid::Uuid::new_v4().to_string(),
            document_ready: false,
            renderer_failed: false,
            active: true,
            state: None,
            teams: None,
            series: None,
            fallback_score,
            failure: None,
            show_teams: false,
            modal_open: false,
            started: Instant::now(),
            turn,
            focus: cx.focus_handle(),
        };
        if view
            .log
            .as_ref()
            .is_some_and(|log| log.len() > 2 * 1024 * 1024 || log.lines().count() > 20_000)
        {
            view.failure = Some("This saved replay exceeds the playback limit (2 MiB / 20,000 lines). The original source is preserved.".into());
            return view;
        }
        let (sender, receiver) = async_channel::bounded(32);
        let creation = platform::for_current_os().create(
            platform::Configuration { sender, artwork },
            window,
            cx,
        );
        match creation {
            #[cfg(not(target_os = "windows"))]
            Ok(platform::Creation::Ready(surface)) => view.webview = Some(Rc::new(surface)),
            #[cfg(target_os = "windows")]
            Ok(platform::Creation::Pending(task)) => {
                view.initializing = true;
                cx.spawn_in(window, async move |view, cx| {
                    // Await construction without borrowing GPUI. Only install the
                    // result after Wry's nested Windows message pump has returned.
                    let result = task.await;
                    let _ = view.update_in(cx, |view, _, cx| {
                        view.initializing = false;
                        view.started = Instant::now();
                        match result {
                            Ok(surface) if !view.renderer_failed => {
                                view.webview = Some(Rc::new(surface))
                            }
                            Ok(_) => {}
                            Err(_) => view.renderer_error(),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Err(_) => view.renderer_error(),
        }
        cx.spawn_in(window, async move |view,cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(40)).await;
                if view.update_in(cx, |view,window,cx| {
                    // Native child surfaces are above GPUI's painted overlays.
                    // Suspend mapping for every modal, retaining the loaded replay.
                    let modal_open = window.has_active_dialog(cx) || window.has_active_sheet(cx);
                    if modal_open != view.modal_open {
                        view.modal_open = modal_open;
                        if modal_open { view.hide(); }
                        else if view.state.is_none() { view.started = Instant::now(); }
                        cx.notify();
                    }
                    if !view.initializing {
                        for _ in 0..16 { match receiver.try_recv() { Ok(message) => view.receive(message,window,cx), Err(_) => break } }
                    }
                    if !view.initializing && view.active && !view.modal_open && view.state.is_none() && view.failure.is_none() && view.started.elapsed() > Duration::from_secs(15) {
                        view.failure = Some("Playback did not become ready. Retry the player; your saved source is preserved.".into());
                        view.renderer_failed = true;
                        view.hide();
                        cx.notify();
                    }
                }).is_err() { break; }
            }
        }).detach();
        view
    }
    fn receive(&mut self, message: Message, window: &mut Window, cx: &mut Context<Self>) {
        if message
            .session()
            .is_some_and(|session| session != self.session || !self.active)
        {
            return;
        }
        match message {
            Message::Ready {} => {
                self.document_ready = true;
                if let Some(log) = self.log.take() {
                    self.command(serde_json::json!({"type":"load","log":log}));
                }
            }
            Message::State { state, .. } => {
                if self.state.as_ref() == Some(&state) {
                    return;
                }
                self.state = Some(state);
            }
            Message::Context { teams, series, .. } => {
                self.teams = Some(teams);
                self.series = series;
            }
            Message::Error { reason, .. } => {
                self.failure = Some(format!(
                    "Playback unavailable ({reason}). The log may be incomplete or unsupported. Your saved source is preserved."
                ));
                self.hide();
            }
            Message::FocusNative { .. } => self.focus.focus(window),
        }
        cx.notify();
    }
    fn command(&self, mut message: serde_json::Value) {
        message["session"] = self.session.clone().into();
        if let Some(webview) = &self.webview {
            let _ = webview.evaluate_script(&format!("window.replayCommand({message})"));
        }
    }
    fn seek(&self, index: u32) {
        self.command(serde_json::json!({"type":"seek","index":index}));
    }
    pub fn can_reuse(&self) -> bool {
        (self.webview.is_some() || self.initializing) && !self.renderer_failed
    }

    fn renderer_error(&mut self) {
        self.renderer_failed = true;
        self.failure = Some(if cfg!(windows) {
            "The replay renderer could not open. Check Microsoft Edge WebView2 Runtime and access to your temporary folder, then retry. Your saved replay is preserved."
        } else {
            "The replay renderer could not open. Check the platform playback runtime, then retry. Your saved replay is preserved."
        }.into());
    }

    /// Retain the renderer, release replay data, and reject obsolete messages.
    pub fn clear(&mut self) {
        self.hide();
        self.session = uuid::Uuid::new_v4().to_string();
        self.command(serde_json::json!({"type":"clear"}));
        self.active = false;
        self.log = None;
        self.state = None;
        self.teams = None;
        self.series = None;
        self.fallback_score = None;
        self.failure = None;
        self.show_teams = false;
    }

    pub fn load_replay(
        &mut self,
        log: String,
        fallback_score: Option<vgc_core::SeriesScore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear();
        self.active = true;
        self.started = Instant::now();
        self.fallback_score = fallback_score;
        self.turn
            .update(cx, |input, cx| input.set_value("", window, cx));
        if log.len() > 2 * 1024 * 1024 || log.lines().count() > 20_000 {
            self.failure = Some("This saved replay exceeds the playback limit (2 MiB / 20,000 lines). The original source is preserved.".into());
        } else if self.document_ready {
            self.command(serde_json::json!({"type":"load","log":log}));
        } else {
            self.log = Some(log);
        }
        cx.notify();
    }

    pub fn hide(&self) {
        self.command(serde_json::json!({"type":"pause"}));
        // GTK can discard a hidden child's allocation. A tab return must
        // restore it even when the GPUI rectangle has not changed.
        self.surface_bounds.set(None);
        if self.surface_visible.replace(false) {
            if let Some(webview) = &self.webview {
                let _ = webview.set_visible(false);
            }
        }
    }
}

impl Render for Playback {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self.state.is_some() && self.failure.is_none();
        let state = self.state.clone();
        let webview = self.webview.clone();
        let surface_bounds = self.surface_bounds.clone();
        let surface_visible = self.surface_visible.clone();
        // WebKitGTK needs a mapped surface to complete its initial load. The
        // native child and page both paint opaque white until replay content is
        // available; waiting for a playback state before mapping deadlocks it.
        let show = self.active && !self.show_teams && self.failure.is_none() && !self.modal_open;
        let layout = replay_layout(
            f32::from(window.viewport_size().width),
            f32::from(window.viewport_size().height),
        );
        let width = layout.player_width;
        let scene_height = layout.scene_height;
        let compact = !layout.side_by_side && window.viewport_size().height < px(620.);
        // A percentage width inside the stacked scroll view can resolve to
        // zero during intrinsic measurement. Use the same explicit column
        // width as the parent so the native scene always has drawable bounds.
        let mut body = div()
            .w(px(width))
            .when(layout.side_by_side, |body| body.h_full())
            .when(!layout.side_by_side, |body| body.flex_shrink_0())
            .min_w_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap_3()
            .when(compact, |body| body.gap_1())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, _, cx| {
                if let Some(state) = &view.state {
                    match event.keystroke.key.as_str() {
                        "space" => view.command(
                            serde_json::json!({"type":if state.playing {"pause"} else {"play"}}),
                        ),
                        "left" => view.seek(state.index.saturating_sub(1)),
                        "right" => view.seek((state.index + 1).min(state.total)),
                        "home" => view.seek(0),
                        "end" => view.seek(state.total),
                        _ => return,
                    }
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .w_full()
                    .flex_shrink_0()
                    .items_center()
                    .gap_3()
                    .child(
                        crate::ui::button("replay-view")
                            .large()
                            .icon(Icon::default().path("icons/play.svg"))
                            .label("Replay")
                            .ghost()
                            .selected(!self.show_teams)
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.show_teams = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        crate::ui::button("teams-view")
                            .large()
                            .icon(Icon::default().path("icons/notes.svg"))
                            .label("Team sheets")
                            .ghost()
                            .selected(self.show_teams)
                            .disabled(self.teams.is_none())
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.show_teams = true;
                                view.hide();
                                cx.notify();
                            })),
                    )
                    .when_some(self.series.as_ref(), |row, series| {
                        let score = series.p1_wins.zip(series.p2_wins).or_else(|| {
                            self.fallback_score
                                .as_ref()
                                .map(|score| (score.p1, score.p2))
                        });
                        let players = self
                            .state
                            .as_ref()
                            .map(|state| (state.p1.as_str(), state.p2.as_str()))
                            .unwrap_or(("Player 1", "Player 2"));
                        row.child(
                            div().text_sm().font_semibold().child(
                                score
                                    .map(|(a, b)| {
                                        format!(
                                            "Before Game {}: {} {a}–{b} {}",
                                            series.game, players.0, players.1
                                        )
                                    })
                                    .unwrap_or_else(|| "Score before this game: unknown".into()),
                            ),
                        )
                    }),
            );
        if let Some(failure) = &self.failure {
            body = body.child(div().text_color(rgb(0xa22328)).child(failure.clone()));
        }
        if self.show_teams {
            // Fill the available height with equal roster rows, rather than
            // packing both sheets into a small band at the top. Keep compact
            // entries on narrow windows and scroll only when the facts need it.
            let columns = if width >= 1232. { 2 } else { 1 };
            let roomy = columns == 2 && f32::from(window.viewport_size().height) >= 800.;
            let large = roomy && width >= 1552.;
            let rows = self
                .teams
                .as_ref()
                .map(|teams| {
                    teams
                        .p1
                        .roster
                        .len()
                        .max(teams.p2.roster.len())
                        .div_ceil(usize::from(columns))
                })
                .unwrap_or(1)
                .max(1);
            let minimum_height = rows as f32 * if roomy { 176. } else { 98. }
                + rows.saturating_sub(1) as f32 * 8.
                + 32.;
            let mut teams_view = div()
                .id("replay-teams")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(
                    div()
                        .h_full()
                        .min_h(px(minimum_height))
                        .grid()
                        .grid_cols(2)
                        .gap_5()
                        .children(
                            self.teams
                                .as_ref()
                                .into_iter()
                                .flat_map(|teams| {
                                    [
                                        (
                                            &teams.p1,
                                            state
                                                .as_ref()
                                                .map(|s| s.p1.as_str())
                                                .unwrap_or("Player 1"),
                                        ),
                                        (
                                            &teams.p2,
                                            state
                                                .as_ref()
                                                .map(|s| s.p2.as_str())
                                                .unwrap_or("Player 2"),
                                        ),
                                    ]
                                })
                                .map(|(team, name)| {
                                    div()
                                        .min_w_0()
                                        .h_full()
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .child(
                                            div()
                                                .font_semibold()
                                                .when(roomy, |view| view.text_size(px(17.)))
                                                .child(name.to_string()),
                                        )
                                        .when(!team.sheet, |view| {
                                            view.child(
                                                div()
                                                    .text_sm()
                                                    .text_color(rgb(0x606773))
                                                    .child("Preview only; sheet not recorded"),
                                            )
                                        })
                                        .child(
                                            div()
                                                .flex_1()
                                                .grid()
                                                .grid_cols(columns)
                                                .grid_rows(rows as u16)
                                                .gap_2()
                                                .children(team.roster.iter().enumerate().map(
                                                    |(index, member)| {
                                                        let columns = usize::from(columns);
                                                        team_member(
                                                            member,
                                                            (index / columns + index % columns) % 2
                                                                != 0,
                                                            roomy,
                                                            large,
                                                        )
                                                    },
                                                )),
                                        )
                                }),
                        ),
                );
            if !layout.side_by_side {
                teams_view = teams_view.h(px(layout.scene_height)).flex_none();
            }
            if self.teams.is_none() {
                teams_view = teams_view.child("Opening team sheets…");
            }
            body = body.child(teams_view);
        } else {
            if self.log.is_some() && !ready && self.failure.is_none() {
                body = body.child("Loading player…");
            }
            body = body.child(canvas(move |bounds,window,cx| {
                if let Some(webview) = &webview {
                    // Check modal state during prepaint too, so the first dialog
                    // frame cannot be covered by an already mapped child.
                    let visible = show && !window.has_active_dialog(cx) && !window.has_active_sheet(cx)
                        && bounds.intersect(&window.content_mask().bounds) == bounds && bounds.size.width > px(1.) && bounds.size.height > px(1.);
                    let rect = (f32::from(bounds.origin.x).round() as i32,f32::from(bounds.origin.y).round() as i32,
                        f32::from(bounds.size.width).round() as u32,f32::from(bounds.size.height).round() as u32);
                    let bounds = wry::Rect {
                            position: wry::dpi::LogicalPosition::new(rect.0,rect.1).into(),
                            size: wry::dpi::LogicalSize::new(rect.2,rect.3).into(),
                    };
                    // Mapping a GTK child can restore an obsolete allocation.
                    // Place it before mapping, then allocate once after mapping.
                    // Ordinary paints retain the cache to preserve animation FPS.
                    if visible && !surface_visible.get() {
                        if webview.set_bounds(bounds).is_ok() && webview.set_visible(true).is_ok() {
                            surface_visible.set(true);
                            if webview.set_bounds(bounds).is_ok() { surface_bounds.set(Some(rect)); }
                        }
                    } else if visible && surface_bounds.get() != Some(rect) {
                        if webview.set_bounds(bounds).is_ok() { surface_bounds.set(Some(rect)); }
                    } else if !visible && surface_visible.get() && webview.set_visible(false).is_ok() {
                        surface_visible.set(false);
                        surface_bounds.set(None);
                    }
                }
            }, |_,_,_,_| {}).bg(rgb(0xffffff)).w_full().h(px(scene_height)).when(!layout.side_by_side, |scene| scene.flex_shrink_0()).min_h(px(100.)))
                .child(div().w_full().flex().flex_row().flex_wrap().flex_shrink_0().justify_center().items_center().gap_3()
                    .when(compact, |row| row.gap_2())
                    // Focus rings extend beyond each control's layout bounds.
                    .when(!layout.side_by_side, |row| row.p_1())
                    .child(crate::ui::button("restart").large().icon(Icon::default().path("icons/restart.svg")).when(!compact, |button| button.label("Restart")).outline().border_color(rgb(0xb8bec7)).tooltip("Restart replay (Home)").disabled(!ready).on_click(cx.listener(|view,_,_,_| view.seek(0))))
                    .child(crate::ui::button("previous-turn").large().icon(Icon::default().path("icons/step-back.svg")).when(!compact, |button| button.label("Previous")).outline().border_color(rgb(0xb8bec7)).tooltip("Previous turn (Left arrow)").disabled(!ready).on_click(cx.listener(|view,_,_,_| { if let Some(state) = &view.state { view.seek(state.index.saturating_sub(1)); } })))
                    .child(crate::ui::button("play-pause").large().icon(Icon::default().path(if state.as_ref().is_some_and(|s|s.playing) { "icons/pause.svg" } else { "icons/play.svg" })).label(if state.as_ref().is_some_and(|s|s.playing) { "Pause" } else { "Play" }).tooltip(if state.as_ref().is_some_and(|s|s.playing) { "Pause (Space)" } else { "Play (Space)" }).primary().disabled(!ready)
                        .on_click(cx.listener(|view,_,_,_| view.command(serde_json::json!({"type":if view.state.as_ref().is_some_and(|s|s.playing) {"pause"} else {"play"}})))))
                    .child(crate::ui::button("next-turn").large().icon(Icon::default().path("icons/step-forward.svg")).when(!compact, |button| button.label("Next")).outline().border_color(rgb(0xb8bec7)).tooltip("Next turn (Right arrow)").disabled(!ready).on_click(cx.listener(|view,_,_,_| { if let Some(state) = &view.state { view.seek((state.index+1).min(state.total)); } })))
                    .child(div().flex().items_center().gap_2().child(div().text_sm().child("Turn"))
                        .child(div().w(px(60.)).child(Input::new(&self.turn).large()))
                        .child(crate::ui::button("go-turn").large().icon(IconName::ArrowRight).label("Go").outline().border_color(rgb(0xb8bec7)).tooltip("Go to entered turn").disabled(!ready).on_click(cx.listener(|view,_,_,cx| {
                        if let (Ok(index),Some(state)) = (view.turn.read(cx).value().parse::<u32>(),&view.state) { if index <= state.total_turns { view.command(serde_json::json!({"type":"turn","index":index})); } }
                    }))))
                    .when_some(state.as_ref(), |row, state| {
                        let turn = if state.ended {
                            "End of saved replay".into()
                        } else {
                            format!("Turn {} of {}", state.turn, state.total_turns)
                        };
                        row.child(div().text_sm().child(turn))
                    }));
            if self
                .state
                .as_ref()
                .is_some_and(|state| state.missing_artwork > 0)
            {
                body = body.child(
                    div()
                        .text_sm()
                        .text_color(rgb(0x606773))
                        .child("Some artwork is unavailable."),
                );
            }
        }
        body
    }
}

fn team_member(member: &Member, alternate: bool, roomy: bool, large: bool) -> Div {
    let lines: Vec<_> = member
        .details
        .as_deref()
        .into_iter()
        .flat_map(|text| text.lines().skip(1))
        .collect();
    let attributes = lines.iter().filter(|line| !line.starts_with("- "));
    let moves = lines.iter().filter_map(|line| line.strip_prefix("- "));
    let sprite_size = if large {
        112.
    } else if roomy {
        96.
    } else {
        64.
    };
    let art = div()
        .relative()
        .size(px(sprite_size))
        .flex_shrink_0()
        .child(crate::assets::pokemon(&member.sprite, sprite_size))
        .when_some(member.item.as_ref(), |view, item| {
            view.child(
                div()
                    .absolute()
                    .bottom_0()
                    .right_0()
                    .child(crate::assets::item_icon(
                        item.icon,
                        if roomy { 32. } else { 24. },
                    )),
            )
        });
    let title = member
        .item
        .as_ref()
        .map(|item| format!("{} @ {}", member.species, item.name))
        .unwrap_or_else(|| member.species.clone());
    div()
        .min_w_0()
        .p_2()
        .bg(rgb(if alternate { 0xeef2f5 } else { 0xfafafa }))
        .text_size(px(if large {
            16.
        } else if roomy {
            14.
        } else {
            13.
        }))
        .line_height(relative(1.25))
        .flex()
        .flex_col()
        .justify_center()
        .gap_1()
        .when(roomy, |view| view.p_3().gap_3())
        .child(
            div()
                .font_semibold()
                .when(roomy, |view| {
                    view.text_size(px(if large { 17. } else { 15. }))
                })
                .child(title),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .when(roomy, |view| view.gap_3())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .when(roomy, |view| view.gap_3())
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_x_2()
                                .when(roomy, |view| view.gap_x_3().gap_y_1())
                                .children(attributes.map(|line| div().child((*line).to_string()))),
                        )
                        .child(
                            div()
                                .grid()
                                .grid_cols(2)
                                .gap_x_2()
                                .when(roomy, |view| view.gap_y_1())
                                .children(
                                    moves.map(|name| div().min_w_0().child(format!("– {name}"))),
                                ),
                        )
                        .when(member.details.is_none(), |view| {
                            view.child(
                                div()
                                    .text_color(rgb(0x606773))
                                    .child("Moves, item, ability and Tera type not recorded."),
                            )
                        }),
                )
                .child(art),
        )
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
