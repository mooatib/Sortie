use gpui::{App, Div, FocusHandle, div, prelude::*, px};
use sortie_core::{FixedKey, Shortcut};

use crate::i18n::{Language, Text, fill};
use crate::shortcuts::{key_label, key_text, shortcut_name};
use crate::theme::Palette;

pub const KEY_CONTEXT: &str = "ShortcutHelp";

const KEYS_WIDTH: f32 = 220.0;

#[derive(Debug, Clone, Copy)]
enum Keys {
    Shortcuts(&'static [Shortcut]),
    Fixed(&'static [FixedKey]),
    Mouse(Text),
}

use FixedKey as Fix;
use Keys::{Fixed, Mouse, Shortcuts};
use Shortcut as Key;

const SECTIONS: &[(Text, &[(Keys, Text)])] = &[
    (
        Text::SectionBrowse,
        &[
            (
                Shortcuts(&[Key::SelectUp, Key::SelectDown]),
                Text::DescUpDown,
            ),
            (
                Shortcuts(&[Key::SelectPrevious, Key::SelectNext]),
                Text::DescLeftRight,
            ),
            (
                Shortcuts(&[Key::ExtendUp, Key::ExtendDown]),
                Text::DescShiftUpDown,
            ),
            (
                Shortcuts(&[Key::ExtendPrevious, Key::ExtendNext]),
                Text::DescShiftLeftRight,
            ),
            (Shortcuts(&[Key::SelectAll]), Text::DescSelectAll),
            (Shortcuts(&[Key::ToggleGrid]), Text::DescGrid),
            (Shortcuts(&[Key::OpenPhoto]), Text::DescOpenPhoto),
            (Mouse(Text::DoubleClick), Text::DescOpenPhoto),
            (Shortcuts(&[Key::ToggleFolderMenu]), Text::DescFolderMenu),
            (
                Fixed(&[Fix::MenuPrevious, Fix::MenuNext, Fix::MenuConfirm]),
                Text::DescMenuKeys,
            ),
            (Shortcuts(&[Key::OpenFolder]), Text::DescOpen),
        ],
    ),
    (
        Text::SectionView,
        &[
            (Shortcuts(&[Key::ZoomToActual]), Text::DescZoomActual),
            (Shortcuts(&[Key::FitToPanel]), Text::DescFit),
            (Shortcuts(&[Key::ZoomIn]), Text::DescZoomIn),
            (Shortcuts(&[Key::ZoomOut]), Text::DescZoomOut),
        ],
    ),
    (
        Text::SectionDecide,
        &[
            (Shortcuts(&[Key::MarkKeep]), Text::DescKeep),
            (Shortcuts(&[Key::MarkReject]), Text::DescReject),
            (Shortcuts(&[Key::MarkUndecided]), Text::DescUndecided),
            (
                Shortcuts(&[
                    Key::SetRating0,
                    Key::SetRating1,
                    Key::SetRating2,
                    Key::SetRating3,
                    Key::SetRating4,
                    Key::SetRating5,
                ]),
                Text::DescRating,
            ),
            (
                Shortcuts(&[
                    Key::SetLabelRed,
                    Key::SetLabelYellow,
                    Key::SetLabelGreen,
                    Key::SetLabelBlue,
                ]),
                Text::DescLabels,
            ),
            (Shortcuts(&[Key::SetLabelPurple]), Text::DescPurple),
            (Shortcuts(&[Key::ClearLabel]), Text::DescClearLabel),
            (Shortcuts(&[Key::UndoEdit]), Text::DescUndo),
        ],
    ),
    (
        Text::Tag,
        &[
            (Shortcuts(&[Key::FocusTagInput]), Text::DescFocusTag),
            (Fixed(&[Fix::TagSubmit]), Text::DescEnter),
            (
                Fixed(&[Fix::TagPreviousSuggestion, Fix::TagNextSuggestion]),
                Text::DescSuggestions,
            ),
            (Fixed(&[Fix::TagLeft, Fix::TagRight]), Text::DescCursor),
            (
                Fixed(&[Fix::TagSelectLeft, Fix::TagSelectRight]),
                Text::DescTagSelection,
            ),
            (Fixed(&[Fix::TagSelectAll]), Text::DescTagSelectAll),
            (Fixed(&[Fix::TagHome, Fix::TagEnd]), Text::DescHomeEnd),
            (
                Fixed(&[Fix::TagBackspace, Fix::TagDelete]),
                Text::DescBackspace,
            ),
            (
                Fixed(&[Fix::TagPaste, Fix::TagCut, Fix::TagCopy]),
                Text::DescClipboard,
            ),
        ],
    ),
    (
        Text::ProcessTitle,
        &[
            (Shortcuts(&[Key::ShowProcess]), Text::DescProcess),
            (Shortcuts(&[Key::RunProcess]), Text::DescRunProcess),
            (Shortcuts(&[Key::UndoLastRun]), Text::UndoLastRun),
        ],
    ),
    (
        Text::SectionGeneral,
        &[
            (Shortcuts(&[Key::ToggleShortcutHelp]), Text::DescHelp),
            (Shortcuts(&[Key::ShowSettings]), Text::DescSettings),
            (
                Fixed(&[Fix::SettingsPrevious, Fix::SettingsNext]),
                Text::DescSettingsMove,
            ),
            (
                Fixed(&[Fix::SettingsLeft, Fix::SettingsRight]),
                Text::DescSettingsChoice,
            ),
            (Fixed(&[Fix::SettingsConfirm]), Text::DescSettingsConfirm),
            (
                Fixed(&[Fix::SettingsReset, Fix::SettingsResetForward]),
                Text::DescSettingsReset,
            ),
            (Fixed(&[Fix::Close]), Text::DescEscape),
        ],
    ),
];

pub fn shortcut_sections() -> impl Iterator<Item = (Text, impl Iterator<Item = Shortcut>)> {
    SECTIONS.iter().map(|(title, rows)| {
        let shortcuts = rows.iter().flat_map(|(keys, _)| match keys {
            Shortcuts(shortcuts) => *shortcuts,
            Fixed(_) | Mouse(_) => &[],
        });
        (*title, shortcuts.copied())
    })
}

fn joined(keys: Vec<String>) -> String {
    keys.join(" / ")
}

fn rows(keys_of_section: &[(Keys, Text)], language: Language, cx: &App) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for (keys, description) in keys_of_section {
        let description = description.get(language).to_string();
        match keys {
            Mouse(gesture) => rows.push((gesture.get(language).to_string(), description)),
            Fixed(fixed) => {
                let labels = fixed.iter().map(|key| key_label(&key.key(), language));
                rows.push((joined(labels.collect()), description));
            }
            Shortcuts(shortcuts) => {
                let labels: Option<Vec<String>> =
                    shortcuts.iter().map(|key| key_text(*key, cx)).collect();
                match labels {
                    Some(labels) => rows.push((joined(labels), description)),
                    None => rows.extend(shortcuts.iter().map(|shortcut| {
                        (
                            key_text(*shortcut, cx)
                                .unwrap_or_else(|| Text::NoKey.get(language).to_string()),
                            shortcut_name(*shortcut, language),
                        )
                    })),
                }
            }
        }
    }
    rows
}

fn closing_keys(language: Language, cx: &App) -> String {
    let separator = format!(" {} ", Text::KeyOr.get(language));
    key_text(Shortcut::ToggleShortcutHelp, cx)
        .into_iter()
        .chain([key_label(&FixedKey::Close.key(), language)])
        .collect::<Vec<_>>()
        .join(&separator)
}

fn section(title: Text, rows: Vec<(String, String)>, language: Language, palette: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_color(palette.text_muted)
                .child(title.get(language)),
        )
        .children(rows.into_iter().map(|(keys, description)| {
            div()
                .flex()
                .flex_row()
                .gap_3()
                .child(div().w(px(KEYS_WIDTH)).flex_none().child(keys))
                .child(div().flex_1().min_w_0().child(description))
        }))
}

pub fn overlay(focus: &FocusHandle, cx: &App) -> impl IntoElement {
    let language = Language::current(cx);
    let palette = Palette::current(cx);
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
                .child(div().text_color(palette.text_muted).child(fill(
                    Text::ShortcutsClose.get(language),
                    &[("keys", &closing_keys(language, cx))],
                ))),
        )
        .children(
            SECTIONS
                .iter()
                .map(|(title, keys)| section(*title, rows(keys, language, cx), language, palette)),
        )
}

#[cfg(test)]
pub(crate) fn all_rows(cx: &App) -> Vec<(String, String)> {
    SECTIONS
        .iter()
        .flat_map(|(_, keys)| rows(keys, Language::current(cx), cx))
        .collect()
}

#[cfg(test)]
pub(crate) fn close_hint(cx: &App) -> String {
    closing_keys(Language::current(cx), cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shortcut_and_fixed_key_is_listed_once() {
        let mut shortcuts: Vec<Shortcut> =
            shortcut_sections().flat_map(|(_, listed)| listed).collect();
        shortcuts.sort();
        assert_eq!(shortcuts, Shortcut::ALL);

        let fixed: Vec<FixedKey> = SECTIONS
            .iter()
            .flat_map(|(_, rows)| rows.iter())
            .flat_map(|(keys, _)| match keys {
                Fixed(fixed) => *fixed,
                Shortcuts(_) | Mouse(_) => &[],
            })
            .copied()
            .collect();
        assert_eq!(fixed.len(), FixedKey::ALL.len());
        assert!(FixedKey::ALL.iter().all(|key| fixed.contains(key)));
    }
}
