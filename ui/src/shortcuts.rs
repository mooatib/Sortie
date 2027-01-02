use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate};
use sortie_core::{FixedKey, Key, Place, Shortcut};

use crate::actions::*;
use crate::{folder_menu, process_panel, settings_screen, shortcut_help, tag_input};

const WINDOW_CONTEXT: &str =
    "SortieWindow && !TagInput && !ProcessPanel && !ShortcutHelp && !FolderMenu && !SettingsScreen";

const TAG_BOX_WITH_TEXT_CONTEXT: &str = "TagInput && !TagInputEmpty";

fn context(place: Place) -> &'static str {
    match place {
        Place::MainWindow => WINDOW_CONTEXT,
        Place::TagBox => TAG_BOX_WITH_TEXT_CONTEXT,
        Place::EmptyTagBox => tag_input::EMPTY_KEY_CONTEXT,
        Place::FolderMenu => folder_menu::KEY_CONTEXT,
        Place::Process => process_panel::KEY_CONTEXT,
        Place::ShortcutHelp => shortcut_help::KEY_CONTEXT,
        Place::Settings => settings_screen::KEY_CONTEXT,
    }
}

fn shortcut_action(shortcut: Shortcut, place: Place) -> Box<dyn Action> {
    match shortcut {
        Shortcut::SelectUp => Box::new(SelectUp),
        Shortcut::SelectDown => Box::new(SelectDown),
        Shortcut::SelectPrevious => Box::new(SelectPrevious),
        Shortcut::SelectNext => Box::new(SelectNext),
        Shortcut::ExtendUp => Box::new(ExtendUp),
        Shortcut::ExtendDown => Box::new(ExtendDown),
        Shortcut::ExtendPrevious => Box::new(ExtendPrevious),
        Shortcut::ExtendNext => Box::new(ExtendNext),
        Shortcut::SelectAll => Box::new(SelectAll),
        Shortcut::ToggleGrid => Box::new(ToggleGrid),
        Shortcut::OpenPhoto => Box::new(OpenPhoto),
        Shortcut::ToggleFolderMenu => Box::new(ToggleFolderMenu),
        Shortcut::OpenFolder => Box::new(OpenFolder),
        Shortcut::ZoomToActual => Box::new(ZoomToActual),
        Shortcut::FitToPanel => Box::new(FitToPanel),
        Shortcut::ZoomIn => Box::new(ZoomIn),
        Shortcut::ZoomOut => Box::new(ZoomOut),
        Shortcut::MarkKeep => Box::new(MarkKeep),
        Shortcut::MarkReject => Box::new(MarkReject),
        Shortcut::MarkUndecided => Box::new(MarkUndecided),
        Shortcut::SetRating0 => Box::new(SetRating0),
        Shortcut::SetRating1 => Box::new(SetRating1),
        Shortcut::SetRating2 => Box::new(SetRating2),
        Shortcut::SetRating3 => Box::new(SetRating3),
        Shortcut::SetRating4 => Box::new(SetRating4),
        Shortcut::SetRating5 => Box::new(SetRating5),
        Shortcut::SetLabelRed => Box::new(SetLabelRed),
        Shortcut::SetLabelYellow => Box::new(SetLabelYellow),
        Shortcut::SetLabelGreen => Box::new(SetLabelGreen),
        Shortcut::SetLabelBlue => Box::new(SetLabelBlue),
        Shortcut::SetLabelPurple => Box::new(SetLabelPurple),
        Shortcut::ClearLabel => Box::new(ClearLabel),
        Shortcut::UndoEdit => Box::new(UndoEdit),
        Shortcut::FocusTagInput => Box::new(FocusTagInput),
        Shortcut::ShowProcess => Box::new(ShowProcess),
        Shortcut::RunProcess => Box::new(RunProcess),
        Shortcut::UndoLastRun => Box::new(UndoLastRun),
        Shortcut::ToggleShortcutHelp if place == Place::ShortcutHelp => Box::new(CloseShortcutHelp),
        Shortcut::ToggleShortcutHelp => Box::new(ToggleShortcutHelp),
        Shortcut::ShowSettings => Box::new(ShowSettings),
    }
}

fn close_action(place: Place) -> Option<Box<dyn Action>> {
    match place {
        Place::MainWindow => None,
        Place::TagBox | Place::EmptyTagBox => Some(Box::new(tag_input::Cancel)),
        Place::FolderMenu => Some(Box::new(ToggleFolderMenu)),
        Place::Process => Some(Box::new(CloseProcess)),
        Place::ShortcutHelp => Some(Box::new(CloseShortcutHelp)),
        Place::Settings => Some(Box::new(CloseSettings)),
    }
}

fn fixed_action(fixed: FixedKey, place: Place) -> Option<Box<dyn Action>> {
    Some(match fixed {
        FixedKey::Close => return close_action(place),
        FixedKey::TagSubmit => Box::new(tag_input::Submit),
        FixedKey::TagPreviousSuggestion => Box::new(tag_input::HighlightPrevious),
        FixedKey::TagNextSuggestion => Box::new(tag_input::HighlightNext),
        FixedKey::TagLeft => Box::new(tag_input::Left),
        FixedKey::TagRight => Box::new(tag_input::Right),
        FixedKey::TagSelectLeft => Box::new(tag_input::SelectLeft),
        FixedKey::TagSelectRight => Box::new(tag_input::SelectRight),
        FixedKey::TagSelectAll => Box::new(tag_input::SelectAll),
        FixedKey::TagHome => Box::new(tag_input::Home),
        FixedKey::TagEnd => Box::new(tag_input::End),
        FixedKey::TagBackspace => Box::new(tag_input::Backspace),
        FixedKey::TagDelete => Box::new(tag_input::Delete),
        FixedKey::TagPaste => Box::new(tag_input::Paste),
        FixedKey::TagCut => Box::new(tag_input::Cut),
        FixedKey::TagCopy => Box::new(tag_input::Copy),
        FixedKey::MenuPrevious => Box::new(PreviousFolderChoice),
        FixedKey::MenuNext => Box::new(NextFolderChoice),
        FixedKey::MenuConfirm => Box::new(ConfirmFolderChoice),
        FixedKey::SettingsLeft => Box::new(PreviousSettingChoice),
        FixedKey::SettingsRight => Box::new(NextSettingChoice),
    })
}

fn binding(key: &Key, action: Box<dyn Action>, place: Place, cx: &App) -> Option<KeyBinding> {
    let predicate = KeyBindingContextPredicate::parse(context(place)).ok()?;
    KeyBinding::load(
        &key.to_string(),
        action,
        Some(predicate.into()),
        false,
        None,
        cx,
    )
    .ok()
}

fn fixed_bindings(cx: &App) -> Vec<KeyBinding> {
    FixedKey::ALL
        .iter()
        .flat_map(|fixed| fixed.places().iter().map(move |place| (*fixed, *place)))
        .filter_map(|(fixed, place)| binding(&fixed.key(), fixed_action(fixed, place)?, place, cx))
        .collect()
}

fn default_bindings(cx: &App) -> Vec<KeyBinding> {
    Shortcut::ALL
        .iter()
        .flat_map(|shortcut| {
            let key = shortcut.default_key();
            shortcut
                .active_places(&key)
                .filter_map(|place| binding(&key, shortcut_action(*shortcut, place), place, cx))
                .collect::<Vec<_>>()
        })
        .collect()
}

pub fn bind_keys(cx: &mut App) {
    let bindings: Vec<KeyBinding> = default_bindings(cx)
        .into_iter()
        .chain(fixed_bindings(cx))
        .collect();
    cx.bind_keys(bindings);
}
