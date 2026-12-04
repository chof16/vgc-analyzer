#[derive(Default)]
pub(crate) struct StatusFailure {
    message: Option<String>,
    from_refresh: bool,
}

impl StatusFailure {
    pub(crate) fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    pub(crate) fn refresh_failed(&mut self, message: String) {
        if self.message.is_none() || self.from_refresh {
            self.message = Some(message);
            self.from_refresh = true;
        }
    }

    pub(crate) fn refresh_succeeded(&mut self) {
        if self.from_refresh {
            self.message = None;
            self.from_refresh = false;
        }
    }

    pub(crate) fn action_finished(&mut self, failure: Option<String>) {
        self.message = failure;
        self.from_refresh = false;
    }
}

#[cfg(test)]
#[path = "failure_tests.rs"]
mod tests;
