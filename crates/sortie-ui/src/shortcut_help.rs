use gpui::{FocusHandle, div, prelude::*, px, rgb};

pub const KEY_CONTEXT: &str = "ShortcutHelp";

const SECTIONS: &[(&str, &[(&str, &str)])] = &[
    (
        "Browse files",
        &[
            (
                "Up / Down",
                "Select the file above or below. In the tag box: highlight a suggestion",
            ),
            (
                "Left / Right",
                "Select the previous or next file. In the tag box: move the cursor",
            ),
            ("Shift + Up / Down", "Extend the file selection up or down"),
            (
                "Shift + Left / Right",
                "Extend the file selection. In the tag box: select text",
            ),
            (
                "Ctrl/Cmd + A",
                "Select all files. In the tag box: select all text",
            ),
            ("G", "Switch between list and grid view"),
            ("Ctrl/Cmd + O", "Open a folder"),
        ],
    ),
    (
        "View the image",
        &[
            ("Z", "Zoom the image to actual size"),
            ("F", "Fit the image to the panel"),
            ("=", "Zoom in"),
            ("-", "Zoom out"),
        ],
    ),
    (
        "Decide and label",
        &[
            ("P", "Keep the selected files"),
            ("X", "Reject the selected files"),
            ("U", "Mark the selected files undecided"),
            ("0 to 5", "Set the rating: 0 clears it, 1 to 5 are stars"),
            ("6, 7, 8, 9", "Set the label to red, yellow, green or blue"),
            ("Ctrl/Cmd + 9", "Set the label to purple"),
            ("L", "Clear the label"),
        ],
    ),
    (
        "Tag",
        &[
            ("T", "Focus the tag box"),
            ("Enter", "Add the typed tag to the selected files"),
            ("Home / End", "Move to the start or end of the tag text"),
            ("Backspace / Delete", "Delete text in the tag box"),
            ("Ctrl/Cmd + V / X / C", "Paste, cut or copy in the tag box"),
        ],
    ),
    (
        "Process",
        &[(
            "Ctrl/Cmd + E",
            "Open the Process panel to preview the moves, then run them",
        )],
    ),
    (
        "General",
        &[
            ("?", "Show or hide this list"),
            (
                "Escape",
                "Close this list or the Process panel, or cancel tag entry",
            ),
        ],
    ),
];

pub fn overlay(focus: &FocusHandle) -> impl IntoElement {
    let sections = SECTIONS.iter().map(|(title, rows)| {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_color(rgb(0x888888)).child(*title))
            .children(rows.iter().map(|(keys, description)| {
                div()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .child(div().w(px(220.)).flex_none().child(*keys))
                    .child(*description)
            }))
    });
    div()
        .id("shortcut-help")
        .overflow_y_scroll()
        .key_context(KEY_CONTEXT)
        .track_focus(focus)
        .absolute()
        .size_full()
        .occlude()
        .flex()
        .flex_col()
        .gap_3()
        .p_3()
        .bg(rgb(0x1e1e1e))
        .text_color(rgb(0xdddddd))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .child(div().text_lg().child("Keyboard shortcuts"))
                .child(
                    div()
                        .text_color(rgb(0x888888))
                        .child("Press ? or Escape to close"),
                ),
        )
        .children(sections)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn shortcut_rows_are_complete_and_unique() {
        let rows: Vec<(&str, &str)> = SECTIONS
            .iter()
            .flat_map(|(_, rows)| rows.iter().copied())
            .collect();
        assert!(!rows.is_empty());
        for (keys, description) in &rows {
            assert!(!keys.is_empty(), "row with empty keys");
            assert!(!description.is_empty(), "row {keys} has no description");
        }
        let unique: HashSet<&str> = rows.iter().map(|(keys, _)| *keys).collect();
        assert_eq!(unique.len(), rows.len(), "duplicate key in shortcut table");
    }
}
