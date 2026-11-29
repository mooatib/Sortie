//! Actions the window responds to. Keys are bound in `lib.rs`.

use gpui::actions;

actions!(
    sortie,
    [
        /// Opens the folder picker and scans the chosen folder.
        OpenFolder,
        /// Moves the selection one row down.
        SelectNext,
        /// Moves the selection one row up.
        SelectPrevious,
        /// Sorts by file name (press again to reverse).
        SortByName,
        /// Sorts by modification time (press again to reverse).
        SortByModified,
        /// Sorts by size (press again to reverse).
        SortBySize,
        /// Sorts by file type (press again to reverse).
        SortByType,
        /// Turns "include subfolders" on or off and rescans.
        ToggleSubfolders,
    ]
);
