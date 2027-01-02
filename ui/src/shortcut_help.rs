use gpui::{FocusHandle, div, prelude::*, px};

use crate::i18n::{Language, Text};
use crate::theme::Palette;

pub const KEY_CONTEXT: &str = "ShortcutHelp";

const SECTIONS: &[(Text, &[(&str, Text)])] = &[
    (
        Text::SectionBrowse,
        &[
            ("Up / Down", Text::DescUpDown),
            ("Left / Right", Text::DescLeftRight),
            ("Shift + Up / Down", Text::DescShiftUpDown),
            ("Shift + Left / Right", Text::DescShiftLeftRight),
            ("Ctrl/Cmd + A", Text::DescSelectAll),
            ("G", Text::DescGrid),
            ("Enter / Double-click", Text::DescOpenPhoto),
            ("O", Text::DescFolderMenu),
            ("Ctrl/Cmd + O", Text::DescOpen),
        ],
    ),
    (
        Text::SectionView,
        &[
            ("Z", Text::DescZoomActual),
            ("F", Text::DescFit),
            ("=", Text::DescZoomIn),
            ("-", Text::DescZoomOut),
        ],
    ),
    (
        Text::SectionDecide,
        &[
            ("P", Text::DescKeep),
            ("X", Text::DescReject),
            ("U", Text::DescUndecided),
            ("0 to 5", Text::DescRating),
            ("6, 7, 8, 9", Text::DescLabels),
            ("Ctrl/Cmd + 9", Text::DescPurple),
            ("L", Text::DescClearLabel),
            ("Ctrl/Cmd + Z", Text::DescUndo),
        ],
    ),
    (
        Text::Tag,
        &[
            ("T", Text::DescFocusTag),
            ("Enter", Text::DescEnter),
            ("Home / End", Text::DescHomeEnd),
            ("Backspace / Delete", Text::DescBackspace),
            ("Ctrl/Cmd + V / X / C", Text::DescClipboard),
        ],
    ),
    (
        Text::ProcessTitle,
        &[
            ("Ctrl/Cmd + E", Text::DescProcess),
            ("Ctrl/Cmd + Enter", Text::DescRunProcess),
        ],
    ),
    (
        Text::SectionGeneral,
        &[
            ("?", Text::DescHelp),
            ("Ctrl/Cmd + ,", Text::DescSettings),
            ("Ctrl/Cmd + T", Text::DescTheme),
            ("Escape", Text::DescEscape),
        ],
    ),
];

pub fn overlay(focus: &FocusHandle, language: Language, palette: Palette) -> impl IntoElement {
    let sections = SECTIONS.iter().map(|(title, rows)| {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_color(palette.text_muted)
                    .child(title.get(language)),
            )
            .children(rows.iter().map(|(keys, description)| {
                div()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .child(div().w(px(220.)).flex_none().child(*keys))
                    .child(description.get(language))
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
        .bg(palette.root_bg)
        .text_color(palette.text)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .child(div().text_lg().child(Text::ShortcutsTitle.get(language)))
                .child(
                    div()
                        .text_color(palette.text_muted)
                        .child(Text::ShortcutsClose.get(language)),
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
        let rows: Vec<(&str, Text)> = SECTIONS
            .iter()
            .flat_map(|(_, rows)| rows.iter().copied())
            .collect();
        assert!(!rows.is_empty());
        for (keys, description) in &rows {
            assert!(!keys.is_empty(), "row with empty keys");
            assert!(
                !description.get(Language::En).is_empty(),
                "row {keys} has no English description"
            );
            assert!(
                !description.get(Language::Fr).is_empty(),
                "row {keys} has no French description"
            );
        }
        let unique: HashSet<&str> = rows.iter().map(|(keys, _)| *keys).collect();
        assert_eq!(unique.len(), rows.len(), "duplicate key in shortcut table");
    }
}
