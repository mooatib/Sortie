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
        /// Marks the selected files Keep (a single file also advances to the next one).
        MarkKeep,
        /// Marks the selected files Reject (a single file also advances to the next one).
        MarkReject,
        /// Clears the decision of the selected files (a single file also advances to the next one).
        MarkUndecided,
        /// Extends the selection one row down (one grid row in the thumbnail grid).
        ExtendDown,
        /// Extends the selection one row up (one grid row in the thumbnail grid).
        ExtendUp,
        /// Extends the selection one file forward.
        ExtendNext,
        /// Extends the selection one file back.
        ExtendPrevious,
        /// Selects every file shown in the list.
        SelectAll,
        /// Removes the star rating of the selected files.
        SetRating0,
        /// Gives the selected files one star.
        SetRating1,
        /// Gives the selected files two stars.
        SetRating2,
        /// Gives the selected files three stars.
        SetRating3,
        /// Gives the selected files four stars.
        SetRating4,
        /// Gives the selected files five stars.
        SetRating5,
        /// Labels the selected files red.
        SetLabelRed,
        /// Labels the selected files yellow.
        SetLabelYellow,
        /// Labels the selected files green.
        SetLabelGreen,
        /// Labels the selected files blue.
        SetLabelBlue,
        /// Labels the selected files purple.
        SetLabelPurple,
        /// Removes the colour label of the selected files.
        ClearLabel,
        /// Moves the keyboard focus to the tag input.
        FocusTagInput,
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
        /// Opens the Process preview for the kept files.
        ShowProcess,
        /// Closes the Process preview.
        CloseProcess,
    ]
);
