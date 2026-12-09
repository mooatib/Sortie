//! GPUI views for Sortie.

mod actions;
mod file_list;
mod left_panel;
mod right_panel;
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

/// Registers the window's key bindings. Call once at startup.
pub fn bind_keys(cx: &mut App) {
    let context = Some("SortieWindow");
    cx.bind_keys([
        KeyBinding::new(OPEN_FOLDER_KEY, OpenFolder, context),
        KeyBinding::new("down", SelectDown, context),
        KeyBinding::new("up", SelectUp, context),
        KeyBinding::new("right", SelectNext, context),
        KeyBinding::new("left", SelectPrevious, context),
        KeyBinding::new("g", ToggleGrid, context),
        KeyBinding::new("z", ZoomToActual, context),
        KeyBinding::new("0", FitToPanel, context),
        KeyBinding::new("=", ZoomIn, context),
        KeyBinding::new("-", ZoomOut, context),
        KeyBinding::new("p", MarkKeep, context),
        KeyBinding::new("x", MarkReject, context),
        KeyBinding::new("u", MarkUndecided, context),
    ]);
}
