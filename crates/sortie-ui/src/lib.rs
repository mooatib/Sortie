//! GPUI views for Sortie.

mod actions;
mod file_list;
mod left_panel;
mod process_panel;
mod right_panel;
mod tag_input;
mod viewer;
mod workspace;

use gpui::{App, KeyBinding};

pub use actions::*;
pub use workspace::SortieWindow;

/// Cmd-O on macOS, Ctrl-O elsewhere.
#[cfg(target_os = "macos")]
const OPEN_FOLDER_KEY: &str = "cmd-o";
/// Cmd-O on macOS, Ctrl-O elsewhere.
#[cfg(not(target_os = "macos"))]
const OPEN_FOLDER_KEY: &str = "ctrl-o";

/// A keystroke string with the platform's main modifier: `cmd-<key>` on macOS, `ctrl-<key>`
/// elsewhere. `KeyBinding::new` does not understand `secondary-`, and needs a `&'static str`.
#[cfg(target_os = "macos")]
macro_rules! mod_key {
    ($key:literal) => {
        concat!("cmd-", $key)
    };
}
/// A keystroke string with the platform's main modifier: `cmd-<key>` on macOS, `ctrl-<key>`
/// elsewhere.
#[cfg(not(target_os = "macos"))]
macro_rules! mod_key {
    ($key:literal) => {
        concat!("ctrl-", $key)
    };
}

/// Context of the window's bindings. `!TagInput` keeps them from firing while the user types a
/// tag: a digit or `p` typed there must be text (and the Process preview has no such shortcuts), not a rating or a Keep.
const WINDOW_CONTEXT: &str = "SortieWindow && !TagInput && !ProcessPanel";

/// Registers the window's key bindings. Call once at startup.
pub fn bind_keys(cx: &mut App) {
    let context = Some(WINDOW_CONTEXT);
    cx.bind_keys([
        // Opening a folder also works from the tag input.
        KeyBinding::new(OPEN_FOLDER_KEY, OpenFolder, Some("SortieWindow")),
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
        KeyBinding::new("z", ZoomToActual, context),
        // 0 is "no stars" now, as in Lightroom, so "fit to panel" moved to F.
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
        KeyBinding::new(mod_key!("e"), ShowProcess, context),
    ]);
    // The Process preview closes with Escape while it has focus.
    cx.bind_keys([KeyBinding::new(
        "escape",
        CloseProcess,
        Some(process_panel::KEY_CONTEXT),
    )]);
    // Editing keys of the tag input. They only apply while it has focus.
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
    ]);
}
