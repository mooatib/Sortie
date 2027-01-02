mod actions;
mod controls;
mod decision_bar;
mod file_list;
mod filter_row;
mod folder_menu;
mod i18n;
mod job_counter;
mod process_panel;
mod right_panel;
mod settings_screen;
mod shortcut_help;
mod tag_input;
mod theme;
mod top_bar;
mod trash;
mod viewer;
mod workspace;

use gpui::{App, KeyBinding};

pub use actions::*;
pub use i18n::Language;
pub use trash::install_os_trash;
pub use workspace::{SortieWindow, preload_settings};

#[cfg(target_os = "macos")]
const OPEN_FOLDER_KEY: &str = "cmd-o";
#[cfg(not(target_os = "macos"))]
const OPEN_FOLDER_KEY: &str = "ctrl-o";

#[cfg(target_os = "macos")]
macro_rules! mod_key {
    ($key:literal) => {
        concat!("cmd-", $key)
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! mod_key {
    ($key:literal) => {
        concat!("ctrl-", $key)
    };
}

#[cfg(test)]
mod tests;

const WINDOW_CONTEXT: &str =
    "SortieWindow && !TagInput && !ProcessPanel && !ShortcutHelp && !FolderMenu && !SettingsScreen";

const SETTINGS_OPENER_CONTEXT: &str =
    "SortieWindow && !ProcessPanel && !ShortcutHelp && !SettingsScreen";

pub fn bind_keys(cx: &mut App) {
    let context = Some(WINDOW_CONTEXT);
    cx.bind_keys([
        KeyBinding::new(
            OPEN_FOLDER_KEY,
            OpenFolder,
            Some("SortieWindow && !ShortcutHelp && !SettingsScreen"),
        ),
        KeyBinding::new("o", ToggleFolderMenu, context),
        KeyBinding::new("down", SelectDown, context),
        KeyBinding::new("up", SelectUp, context),
        KeyBinding::new("right", SelectNext, context),
        KeyBinding::new("left", SelectPrevious, context),
        KeyBinding::new("shift-down", ExtendDown, context),
        KeyBinding::new("shift-up", ExtendUp, context),
        KeyBinding::new("shift-right", ExtendNext, context),
        KeyBinding::new("shift-left", ExtendPrevious, context),
        KeyBinding::new(mod_key!("a"), SelectAll, context),
        KeyBinding::new("g", ToggleGrid, context),
        KeyBinding::new("enter", OpenPhoto, context),
        KeyBinding::new("z", ZoomToActual, context),
        KeyBinding::new("f", FitToPanel, context),
        KeyBinding::new("=", ZoomIn, context),
        KeyBinding::new("-", ZoomOut, context),
        KeyBinding::new("p", MarkKeep, context),
        KeyBinding::new("x", MarkReject, context),
        KeyBinding::new("u", MarkUndecided, context),
        KeyBinding::new("0", SetRating0, context),
        KeyBinding::new("1", SetRating1, context),
        KeyBinding::new("2", SetRating2, context),
        KeyBinding::new("3", SetRating3, context),
        KeyBinding::new("4", SetRating4, context),
        KeyBinding::new("5", SetRating5, context),
        KeyBinding::new("6", SetLabelRed, context),
        KeyBinding::new("7", SetLabelYellow, context),
        KeyBinding::new("8", SetLabelGreen, context),
        KeyBinding::new("9", SetLabelBlue, context),
        KeyBinding::new(mod_key!("9"), SetLabelPurple, context),
        KeyBinding::new("l", ClearLabel, context),
        KeyBinding::new("t", FocusTagInput, context),
        KeyBinding::new(mod_key!("z"), UndoEdit, context),
        KeyBinding::new(mod_key!("e"), ShowProcess, context),
        KeyBinding::new(mod_key!("t"), ToggleTheme, context),
        KeyBinding::new("?", ToggleShortcutHelp, context),
    ]);
    cx.bind_keys([
        KeyBinding::new("?", CloseShortcutHelp, Some(shortcut_help::KEY_CONTEXT)),
        KeyBinding::new(
            "escape",
            CloseShortcutHelp,
            Some(shortcut_help::KEY_CONTEXT),
        ),
    ]);
    cx.bind_keys([
        KeyBinding::new("escape", CloseProcess, Some(process_panel::KEY_CONTEXT)),
        KeyBinding::new(
            mod_key!("enter"),
            RunProcess,
            Some(process_panel::KEY_CONTEXT),
        ),
        KeyBinding::new(mod_key!("z"), UndoLastRun, Some(process_panel::KEY_CONTEXT)),
    ]);
    let settings_context = Some(settings_screen::KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new(mod_key!(","), ShowSettings, Some(SETTINGS_OPENER_CONTEXT)),
        KeyBinding::new("escape", CloseSettings, settings_context),
        KeyBinding::new("right", NextSettingChoice, settings_context),
        KeyBinding::new("left", PreviousSettingChoice, settings_context),
        KeyBinding::new(mod_key!("t"), ToggleTheme, settings_context),
    ]);
    let menu_context = Some(folder_menu::KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("o", ToggleFolderMenu, menu_context),
        KeyBinding::new("escape", ToggleFolderMenu, menu_context),
        KeyBinding::new("down", NextFolderChoice, menu_context),
        KeyBinding::new("up", PreviousFolderChoice, menu_context),
        KeyBinding::new("enter", ConfirmFolderChoice, menu_context),
    ]);
    let tag_context = Some(tag_input::KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("enter", tag_input::Submit, tag_context),
        KeyBinding::new("escape", tag_input::Cancel, tag_context),
        KeyBinding::new("down", tag_input::HighlightNext, tag_context),
        KeyBinding::new("up", tag_input::HighlightPrevious, tag_context),
        KeyBinding::new("backspace", tag_input::Backspace, tag_context),
        KeyBinding::new("delete", tag_input::Delete, tag_context),
        KeyBinding::new("left", tag_input::Left, tag_context),
        KeyBinding::new("right", tag_input::Right, tag_context),
        KeyBinding::new("shift-left", tag_input::SelectLeft, tag_context),
        KeyBinding::new("shift-right", tag_input::SelectRight, tag_context),
        KeyBinding::new(mod_key!("a"), tag_input::SelectAll, tag_context),
        KeyBinding::new("home", tag_input::Home, tag_context),
        KeyBinding::new("end", tag_input::End, tag_context),
        KeyBinding::new(mod_key!("v"), tag_input::Paste, tag_context),
        KeyBinding::new(mod_key!("x"), tag_input::Cut, tag_context),
        KeyBinding::new(mod_key!("c"), tag_input::Copy, tag_context),
        KeyBinding::new(mod_key!("z"), UndoEdit, Some(tag_input::EMPTY_KEY_CONTEXT)),
    ]);
}
