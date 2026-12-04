use super::*;
use core::prelude::v1::test;

fn welcome(pending: bool) -> Option<Welcome> {
    Some(Welcome {
        pending,
        store_url: None,
    })
}

#[test]
fn the_welcome_waits_for_the_library_and_hides_once_dismissed() {
    let mut state = State::default();
    assert!(!state.showing());
    state.welcome = welcome(false);
    assert!(!state.showing());
    state.welcome = welcome(true);
    assert!(state.showing());
    state.dismissed = true;
    assert!(!state.showing());
}
