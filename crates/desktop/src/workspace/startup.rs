use super::*;

impl Workspace {
    pub fn new(
        directory: PathBuf,
        isolated: bool,
        runtime: Arc<tokio::runtime::Runtime>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (sender, receiver) = async_channel::bounded(32);
        let tx = sender.clone();
        let updates = settings::State::new(directory.clone());
        runtime.spawn(async move {
            let opened = Services::open(directory).await;
            if let Ok(service) = &opened {
                service.start_capture().await;
            }
            let _ = tx.send(Event::Opened(opened)).await;
        });
        cx.spawn_in(window, async move |view, cx| {
            while let Ok(event) = receiver.recv().await {
                if view
                    .update_in(cx, |view, window, cx| view.receive(event, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn_in(window, async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                if view.update_in(cx, |view, _, cx| view.poll(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let search = ui::input("Player or format", 128, window, cx);
        let saved_from = cx.new(|cx| DatePickerState::new(window, cx).date_format("%-d %b %Y"));
        let saved_through = cx.new(|cx| DatePickerState::new(window, cx).date_format("%-d %b %Y"));
        let format = ui::choices(vec!["All formats".into()], Some(0), window, cx);
        let library_team = ui::choices(vec!["All teams".into()], Some(0), window, cx);
        let library_mode = ui::choices(
            vec!["All games".into(), "Captured series".into()],
            Some(0),
            window,
            cx,
        );
        let page_size_choice = ui::choices(
            vec!["10".into(), "25".into(), "50".into()],
            Some(2),
            window,
            cx,
        );
        let subscriptions = vec![
            cx.subscribe(&search, |view, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    view.schedule_library_filter(cx);
                }
            }),
            cx.subscribe(&format, |view, _, _: &SelectEvent<Vec<String>>, cx| {
                view.apply_library(cx)
            }),
            cx.subscribe(
                &library_team,
                |view, _, _: &SelectEvent<Vec<String>>, cx| view.apply_library(cx),
            ),
            cx.subscribe(
                &library_mode,
                |view, _, _: &SelectEvent<Vec<String>>, cx| view.apply_library(cx),
            ),
            cx.subscribe(
                &page_size_choice,
                |view, _, _: &SelectEvent<Vec<String>>, cx| view.apply_library(cx),
            ),
            cx.subscribe(&saved_from, |view, _, _: &DatePickerEvent, cx| {
                view.apply_library(cx)
            }),
            cx.subscribe(&saved_through, |view, _, _: &DatePickerEvent, cx| {
                view.apply_library(cx)
            }),
        ];
        let teams = teams::State::new(window, cx);
        let sets = sets::State::new(window, cx);
        let notes = notes::State::new(window, cx);
        let home_format = ui::choices(vec![], None, window, cx);
        let home_format_subscription =
            cx.subscribe(&home_format, |view, _, _: &SelectEvent<Vec<String>>, cx| {
                view.apply_home_format(cx);
            });
        Self {
            runtime,
            sender,
            service: None,
            isolated,
            startup_failure: None,
            page: Page::Home,
            hovered_nav: None,
            return_page: Page::Home,
            scroll: ScrollHandle::new(),
            return_scroll: point(px(0.), px(0.)),
            options_epoch: 0,
            options_loading: false,
            options_dirty: false,
            options_failure: None,
            option_formats: vec![],
            teams,
            sets,
            notes,
            last_refresh: Instant::now(),
            replays: replays::State {
                library_groups: vec![],
                library_list: ListState::new(0, ListAlignment::Top, px(200.)),
                library_row_focus: vec![],
                evidence_epoch: 0,
                reprocessing: false,
                library_filter: LibraryFilter::default(),
                filters_open: false,
                offset: 0,
                library_epoch: 0,
                library_loading: false,
                library_failure: None,
                page_size: 50,
                page_size_choice,
                pager: ui::PageJump::new(window, cx, Workspace::jump_library_page),
                review_scroll: ScrollHandle::new(),
                library_has_more: false,
                library_filter_failure: None,
                library_search_task: None,
                _library_subscriptions: subscriptions,
                search,
                saved_from,
                saved_through,
                format,
                library_team,
                library_teams: vec![],
                library_mode,
                expanded: HashSet::new(),
                expanded_pages: HashMap::new(),
                observations: HashMap::new(),
                ratings: HashMap::new(),
                loading_ratings: HashSet::new(),
                results: HashMap::new(),
                observing: HashSet::new(),
                resolving: HashSet::new(),
                selected: None,
                source: None,
                series_games: vec![],
                series_failure: None,
                manual_tabs: None,
                manual_tabs_failure: None,
                source_epoch: 0,
                source_loading: false,
                source_failure: None,
                playback: None,
            },
            reports: reports::State {
                home: None,
                home_epoch: 0,
                home_loading: false,
                home_dirty: false,
                home_failure: None,
                activity_set_return: None,
                team_stats: reports::TeamStatsState::new(window, cx),
                comparison: reports::ComparisonState::new(window, cx),
                home_format,
                _home_format_subscription: home_format_subscription,
                home_contexts: vec![],
                home_player: String::new(),
                home_rating_filter: None,
                home_rating: None,
                home_rating_epoch: 0,
                home_rating_loading: false,
                home_rating_dirty: false,
                home_rating_failure: None,
                recent: vec![],
                recent_loading: false,
                recent_failure: None,
                report_fields: reports::Fields::new(window, cx),
                report_filter: None,
                report: None,
                report_epoch: 0,
                report_loading: false,
                report_failure: None,
                report_editing: true,
                report_pages: [0; 6],
            },
            imports: imports::State {
                import_url: ui::input("https://replay.pokemonshowdown.com/…", 2048, window, cx),
                import_id: None,
                import_status: None,
                preview_page: 0,
                import_loading: false,
                import_failure: None,
            },
            capture: capture::State {
                overview: None,
                capture_loading: false,
                capture_mutating: false,
                capture_failure: capture::StatusFailure::default(),
                copied_pairing_code: None,
                auto_sets: capture::AutoSets::new(window, cx),
                advanced: false,
            },
            updates,
            welcome: welcome::State::default(),
        }
    }
}
