use super::*;

#[test]
fn a_failed_refresh_is_cleared_by_the_next_successful_refresh() {
    let mut failure = StatusFailure::default();
    failure.refresh_failed("unreadable".into());
    assert_eq!(failure.message(), Some("unreadable"));
    failure.refresh_failed("still unreadable".into());
    assert_eq!(failure.message(), Some("still unreadable"));
    failure.refresh_succeeded();
    assert_eq!(failure.message(), None);
}

#[test]
fn a_failed_pause_or_resume_survives_successful_refreshes() {
    let mut failure = StatusFailure::default();
    failure.action_finished(Some("could not pause".into()));
    failure.refresh_succeeded();
    assert_eq!(failure.message(), Some("could not pause"));
    failure.refresh_failed("unreadable".into());
    assert_eq!(failure.message(), Some("could not pause"));
    failure.refresh_succeeded();
    assert_eq!(failure.message(), Some("could not pause"));
}

#[test]
fn a_successful_action_clears_any_failure() {
    let mut failure = StatusFailure::default();
    failure.refresh_failed("unreadable".into());
    failure.action_finished(None);
    assert_eq!(failure.message(), None);
    failure.action_finished(Some("could not resume".into()));
    failure.action_finished(None);
    assert_eq!(failure.message(), None);
    failure.refresh_failed("unreadable again".into());
    failure.refresh_succeeded();
    assert_eq!(failure.message(), None);
}
