# Open issues

Known problems and deliberate gaps that are not fixed yet. Remove an entry when its fix lands.

## From the code review of the folder list (Step 1, PR #4)


## From RAW preview (Phase B step 5, PR #11)

- **RAW preview is untested on real files.** Only synthetic DNG and RAF fixtures were used, and the app was not run in a window. Fix: open real DNG and RAF files from several cameras (and a lossy-compressed DNG) in the viewer and confirm the preview, orientation and speed. Found in `core/src/preview/raw.rs`.
- **DNG orientation can be applied twice.** When an embedded JPEG has no EXIF Orientation tag, the DNG's IFD0 orientation is applied. A preview that was already rotated upright and carries no tag would be rotated again. Fix: confirm against real DNGs which cameras do this, then decide whether to drop the fallback. Found in `core/src/preview/decode.rs` and `raw.rs` (`jpeg_has_exif_orientation`).

## From the code review of the thumbnail grid (Step 6, PR #12)

- **Scroll is not re-anchored when the column count changes.** `record_grid_width` updates `columns` but the grid scroll is in whole rows, so after a resize the selected tile can leave the viewport until the next arrow key. Fix: scroll to the selected position after changing `columns`. Found in `ui/src/file_list.rs`.
- **A failed thumbnail stays a placeholder until the next scan.** Every `ThumbnailError`, including a transient `Io` one (locked file, network blip), goes into `thumbs_failed`, which only `reset_thumbnails` clears. Retrying `Io` errors naively would loop on vanished files, so it needs a retry limit or backoff. Also keep the error value instead of `()` in `ThumbResult` (it is only logged to stderr today).
- **Rating and tag badges are missing (LST-02).** Only the decision badge exists; add the others in Phase C step 7 when ratings and tags exist.

## From the operation journal and Copy (Phase D step 9b, PR #19)

- **Two Sortie instances can interfere.** `recover_interrupted` runs at every startup and assumes no other process is mid-run. A second instance could mark the first one's in-flight operations as failed and flip its run to cancelled. Fix: record an owner (pid or session id) on each run, or hold a lock while a run is live. Found in `core/src/journal/recover.rs`.
- **Closing the panel mid-run.** Escape cancels the copy without a prompt and discards the result. A large file keeps copying in the background, and a reopened panel shows Idle, so Run or Undo can overlap the old job. Fix: confirm before closing, or keep the run attached to the window. Found in `ui/src/process_panel.rs`.
- **`OsTrash` is only partly verified against a real trash.** Checked on Linux (ext4 and tmpfs, `trash` 5.4.0) with a throwaway harness and a redirected `XDG_DATA_HOME`: an ordinary file, non-UTF-8 file and folder names, two files with the same original path, a symlink, a missing file, and restore onto an occupied path (refused, nothing overwritten), both in the home trash and in the `.Trash-$uid` folder of a second mount (`/dev/shm`). Restore was done with `trash::os_limited`, because Sortie has no restore from the trash of its own. Not verified: Windows, macOS, physical external drives (FAT, exFAT, NTFS), network shares, the shared `.Trash/$uid` layout, the fallback to the home trash when a drive's top folder is not writable, restoring from a desktop file manager, and Undo by hand in a window. Two limits of the `trash` crate were seen. A name longer than 245 bytes is refused with "File name too long" and the file stays where it was. An entry in `.Trash-$uid` records the absolute original path, where the freedesktop specification recommends one relative to the drive's top folder, so a restore after the drive is mounted elsewhere would aim at the old location (not tried). Fix: try the unverified cases by hand; the two limits need a change in the `trash` crate. Found in `core/src/journal/trash.rs`.

## From Move and Organize in place (Phase D step 9c, PR #20)

- **Same-filesystem move has a small overwrite race on Windows and on filesystems that reject the no-replace rename flag.** Linux and macOS use `renameat_with` with `NOREPLACE`. Windows, and Linux or macOS filesystems or kernels that reject the flag (for example NFS, some FUSE drivers, and possibly FAT and exFAT volumes on macOS, which has not been checked), use a hard link then unlink; where hard links are also unsupported this falls back to an exists-check plus `rename`, which replaces a file that appears in between. Fix for Windows: `MoveFileEx` without `REPLACE_EXISTING`, which needs a design decision because it needs `unsafe` or a new dependency. Found in `core/src/journal/mv.rs` (`rename_by_linking`).
- **The original of a cross-device move stays in the OS trash after undo.** Undo of a cross-device move now refuses, and reports, a moved file that changed since the move (the journaled hash is checked first), but the original that the move sent to the trash is not restored from it.
- **The cross-device move path was only tested through an injected rename error**, not on two real filesystems, and Move, Organize and their undo were not run by hand in a window.
- **A symlink cannot be moved across filesystems** and is reported as a per-file error; decide whether that should instead recreate the link.

## From Rejected files (Phase D step 9d)

- **Copy also moves rejected files by default.** `move_rejected` is on for every strategy, so a Copy run relocates rejects out of the source folder. The preview lists them as moves, but a user who chose Copy may not expect it. Decide whether the default should depend on the strategy. Found in `core/src/plan/mod.rs`.
- **The Process header counts rejects from the session, not the plan.** Files already in `_rejected` or vanished are counted although the plan skips them. Fix: build the count from the `OperationPlan`. Found in `ui/src/process_panel.rs`.
- **Reject moves were not run by hand in a window.**

## From XMP sidecars (Phase D step 9e)

- **Embedded XMP is untouched.** Only sidecars are written, so tags are not visible to tools that read metadata inside the image. Embedded XMP/IPTC is deferred (see CLAUDE.md open decisions).
- **The sidecar format was not checked against Lightroom, digiKam or darktable**, and sidecars were not written or undone by hand in a window.
- **Merging never clears.** A removed tag, a rating set back to zero or a label set back to none does not clear the value already in an existing sidecar, and the reject marker (rating -1) is not written or removed.
- **A nested `rdf:Description` is left as it is.** Only top-level descriptions have their rating, label and subject merged.

