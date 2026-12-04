use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Player,
    Dialog,
    Set,
}

#[derive(Clone, Copy)]
pub(crate) enum Change {
    Added,
    Edited,
    Removed,
}

impl Change {
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::Added => "Note added.",
            Self::Edited => "Note updated.",
            Self::Removed => "Note removed.",
        }
    }
}

pub(crate) enum Event {
    Loaded(Kind, u64, Result<NotePage, AppError>),
    Saved(Kind, u64, Change, Result<RecordNote, AppError>),
}

pub(super) struct Editor {
    pub(super) target: Option<NoteTarget>,
    pub(super) epoch: u64,
    pub(super) items: Vec<RecordNote>,
    pub(super) input: Entity<InputState>,
    pub(super) loading: bool,
    pub(super) busy: bool,
    pub(super) loaded: bool,
    pub(super) reset_draft: bool,
    pub(super) failure: Option<String>,
    pub(super) notice: Option<String>,
    pub(super) notice_task: Option<Task<()>>,
    pub(super) editing: Option<(String, u32)>,
    pub(super) confirm_remove: Option<String>,
    pub(super) draft_id: String,
    pub(super) offset: u32,
    pub(super) has_more: bool,
    _input_changes: Subscription,
}

impl Editor {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let input = ui::notes_input("Write a new note…", window, cx);
        let changes = cx.subscribe_in(
            &input,
            window,
            |view, _, event: &gpui_component::input::InputEvent, window, cx| {
                if matches!(event, gpui_component::input::InputEvent::Change) {
                    if view.notes.dialog_open {
                        window.refresh();
                    }
                    cx.notify();
                }
            },
        );
        Self {
            target: None,
            epoch: 0,
            items: vec![],
            input,
            loading: false,
            busy: false,
            loaded: false,
            reset_draft: false,
            failure: None,
            notice: None,
            notice_task: None,
            editing: None,
            confirm_remove: None,
            draft_id: uuid::Uuid::new_v4().to_string(),
            offset: 0,
            has_more: false,
            _input_changes: changes,
        }
    }
}

pub(crate) struct State {
    pub(super) player: Editor,
    pub(super) dialog: Editor,
    pub(super) set: Editor,
    pub(super) dialog_open: bool,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self {
            player: Editor::new(window, cx),
            dialog: Editor::new(window, cx),
            set: Editor::new(window, cx),
            dialog_open: false,
        }
    }
    pub(super) fn editor(&self, kind: Kind) -> &Editor {
        match kind {
            Kind::Player => &self.player,
            Kind::Dialog => &self.dialog,
            Kind::Set => &self.set,
        }
    }
    pub(super) fn editor_mut(&mut self, kind: Kind) -> &mut Editor {
        match kind {
            Kind::Player => &mut self.player,
            Kind::Dialog => &mut self.dialog,
            Kind::Set => &mut self.set,
        }
    }
}
