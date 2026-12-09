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
        /// Moves the selection one row down (one grid row in the thumbnail grid).
        SelectDown,
        /// Moves the selection one row up (one grid row in the thumbnail grid).
        SelectUp,
        /// Switches between the detailed list and the thumbnail grid.
        ToggleGrid,
        /// Marks the selected file Keep, then selects the next one.
        MarkKeep,
        /// Marks the selected file Reject, then selects the next one.
        MarkReject,
        /// Clears the decision of the selected file, then selects the next one.
        MarkUndecided,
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
        /// Shows the image at actual size (one image pixel per screen pixel).
        ZoomToActual,
        /// Fits the image to the panel.
        FitToPanel,
        /// Zooms the image in.
        ZoomIn,
        /// Zooms the image out.
        ZoomOut,
    ]
);
