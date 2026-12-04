use super::*;

#[derive(Default)]
pub(crate) struct State {
    pub(crate) welcome: Option<Welcome>,
    pub(crate) dismissed: bool,
}

impl State {
    pub(crate) fn showing(&self) -> bool {
        !self.dismissed && self.welcome.as_ref().is_some_and(|welcome| welcome.pending)
    }
}

pub(crate) type Event = Result<Welcome, AppError>;

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
