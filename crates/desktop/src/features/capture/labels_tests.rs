use super::*;

#[test]
fn last_seen_uses_the_largest_whole_unit() {
    assert_eq!(last_seen(0), "just now");
    assert_eq!(last_seen(59), "just now");
    assert_eq!(last_seen(60), "1 min ago");
    assert_eq!(last_seen(3599), "59 min ago");
    assert_eq!(last_seen(3600), "1 h ago");
    assert_eq!(last_seen(86_399), "23 h ago");
    assert_eq!(last_seen(86_400), "1 d ago");
    assert_eq!(last_seen(-5), "just now");
}

#[test]
fn the_countdown_shows_minutes_and_padded_seconds() {
    assert_eq!(countdown(120), "2:00");
    assert_eq!(countdown(65), "1:05");
    assert_eq!(countdown(9), "0:09");
    assert_eq!(countdown(0), "0:00");
}

#[test]
fn the_copy_button_confirms_the_copy_and_explains_the_clipboard_cleanup() {
    let idle = copy_button(false);
    assert_eq!(
        (idle.icon, idle.label, idle.note),
        ("copy", "Copy code", None)
    );
    let copied = copy_button(true);
    assert_eq!((copied.icon, copied.label), ("check", "Copied"));
    assert!(copied.note.is_some_and(|note| note.contains("cleared")));
}
