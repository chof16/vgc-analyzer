use super::*;

#[test]
fn the_welcome_shows_only_for_an_empty_unpaired_library() {
    assert!(welcome_pending(false, 0));
    assert!(!welcome_pending(true, 0));
    assert!(!welcome_pending(false, 1));
    assert!(!welcome_pending(true, 3));
}
