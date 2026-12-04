pub(super) fn last_seen(seconds_ago: i64) -> String {
    match seconds_ago {
        ..60 => "just now".into(),
        60..3600 => format!("{} min ago", seconds_ago / 60),
        3600..86_400 => format!("{} h ago", seconds_ago / 3600),
        _ => format!("{} d ago", seconds_ago / 86_400),
    }
}

pub(super) fn countdown(seconds_left: u64) -> String {
    format!("{}:{:02}", seconds_left / 60, seconds_left % 60)
}

pub(super) struct CopyButton {
    pub(super) icon: &'static str,
    pub(super) label: &'static str,
    pub(super) note: Option<&'static str>,
}

pub(super) fn copy_button(copied: bool) -> CopyButton {
    if copied {
        CopyButton {
            icon: "check",
            label: "Copied",
            note: Some(
                "The code is in your clipboard. It is cleared from the clipboard when pairing ends.",
            ),
        }
    } else {
        CopyButton {
            icon: "copy",
            label: "Copy code",
            note: None,
        }
    }
}

#[cfg(test)]
#[path = "labels_tests.rs"]
mod tests;
