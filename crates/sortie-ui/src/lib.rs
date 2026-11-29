//! GPUI views for Sortie.

mod actions;
mod file_list;
mod left_panel;
mod right_panel;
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
    cx.bind_keys([
        KeyBinding::new(OPEN_FOLDER_KEY, OpenFolder, Some("SortieWindow")),
        KeyBinding::new("down", SelectNext, Some("SortieWindow")),
        KeyBinding::new("up", SelectPrevious, Some("SortieWindow")),
    ]);
}
