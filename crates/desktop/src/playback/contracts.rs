use serde::Deserialize;

#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct State {
    pub(super) index: u32,
    pub(super) total: u32,
    pub(super) total_turns: u32,
    pub(super) turn: u32,
    pub(super) playing: bool,
    pub(super) ended: bool,
    pub(super) omitted: u32,
    pub(super) missing_artwork: u32,
    pub(super) p1: String,
    pub(super) p2: String,
    pub(super) format: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Member {
    pub(super) species: String,
    pub(super) details: Option<String>,
    pub(super) sprite: String,
    pub(super) item: Option<Item>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Item {
    pub(super) name: String,
    pub(super) icon: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Team {
    pub(super) roster: Vec<Member>,
    pub(super) sheet: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Teams {
    pub(super) p1: Team,
    pub(super) p2: Team,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Series {
    pub(super) game: u32,
    pub(super) best_of: u32,
    pub(super) p1_wins: Option<u32>,
    pub(super) p2_wins: Option<u32>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Message {
    Ready {},
    State {
        session: String,
        #[serde(flatten)]
        state: State,
    },
    Context {
        session: String,
        teams: Teams,
        series: Option<Series>,
    },
    Error {
        session: String,
        reason: String,
    },
    FocusNative {
        session: String,
    },
}

impl Message {
    pub(super) fn session(&self) -> Option<&str> {
        match self {
            Self::Ready {} => None,
            Self::State { session, .. }
            | Self::Context { session, .. }
            | Self::Error { session, .. }
            | Self::FocusNative { session } => Some(session),
        }
    }
}
