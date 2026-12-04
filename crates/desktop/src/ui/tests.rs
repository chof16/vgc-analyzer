use super::*;

#[::core::prelude::v1::test]
fn note_editors_open_with_room_for_a_sentence_and_grow_for_longer_notes() {
    let (min_rows, max_rows) = NOTE_ROWS;
    assert!(min_rows > 1);
    assert!(max_rows > min_rows);
}

#[::core::prelude::v1::test]
fn saved_dates_use_local_calendar_and_preserve_unknowns() {
    let zone = chrono::FixedOffset::east_opt(3600).unwrap();
    assert_eq!(
        saved_at_in("2026-11-04T23:30:10.123Z", &zone),
        "5 Nov 2026, 00:30"
    );
    assert_eq!(
        saved_at_in("2026-11-05T00:30:10+01:00", &zone),
        "5 Nov 2026, 00:30"
    );
    for invalid in ["", "2026-02-30T12:00:00Z", "not a date"] {
        assert_eq!(saved_at_in(invalid, &zone), "Date unavailable");
    }
}
