# Open issues

Known problems and deliberate gaps that are not fixed yet. Remove an entry when its fix lands.

## From the code review of the folder list (Step 1, PR #4)

- **Superseded scans keep running.** Starting a new scan bumps the generation, but the old scan still walks its whole tree on a background thread and its result is thrown away. Fix: pass a cancel flag into `sortie-core`'s `scan` and check it in the walk loop. Needs a design decision on the flag's type and where it lives. Found in `ui/src/workspace.rs` (`start_scan`).
- **Sorting runs on the UI thread.** `FileListView::sort_by` sorts every entry on the UI thread on each header click, which CLAUDE.md forbids for blocking work. The Type sort also allocates a `String` per comparison (`extension_lossy` in `file_entry.rs`, called from `sort.rs`). Fix: move the sort to the background executor, or compare extensions without allocating. The earlier decision to sort on the UI thread was recorded in a `file_list.rs` comment that has since been removed, so the decision itself needs revisiting first.

## From RAW preview (Phase B step 5, PR #11)

- **RAW preview is untested on real files.** Only synthetic DNG and RAF fixtures were used, and the app was not run in a window. Fix: open real DNG and RAF files from several cameras (and a lossy-compressed DNG) in the viewer and confirm the preview, orientation and speed. Found in `core/src/preview/raw.rs`.
- **DNG orientation can be applied twice.** When an embedded JPEG has no EXIF Orientation tag, the DNG's IFD0 orientation is applied. A preview that was already rotated upright and carries no tag would be rotated again. Fix: confirm against real DNGs which cameras do this, then decide whether to drop the fallback. Found in `core/src/preview/decode.rs` and `raw.rs` (`jpeg_has_exif_orientation`).

## From the code review of the thumbnail grid (Step 6, PR #12)

- **Scroll is not re-anchored when the column count changes.** `record_grid_width` updates `columns` but the grid scroll is in whole rows, so after a resize the selected tile can leave the viewport until the next arrow key. Fix: scroll to the selected position after changing `columns`. Found in `ui/src/file_list.rs`.
- **A failed thumbnail stays a placeholder until the next scan.** Every `ThumbnailError`, including a transient `Io` one (locked file, network blip), goes into `thumbs_failed`, which only `reset_thumbnails` clears. Retrying `Io` errors naively would loop on vanished files, so it needs a retry limit or backoff. Also keep the error value instead of `()` in `ThumbResult` (it is only logged to stderr today).
- **The in-flight cap is not enforced across session switches.** `reset_thumbnails` clears `thumbs_in_flight` while old jobs still run, so up to 6 stale plus 6 new jobs can run at once. Fix: a separate running-jobs counter that is not cleared on reset. `thumb_keys` also keeps paths the LRU already evicted until the next reset.
- **The grid header has no Type sort**, and its Size and Modified cells use arbitrary widths (a cut-off "Modified" label is likely). Fix: reuse the list-mode header cells or confirm the omission.
- **In-memory thumbnails go stale after an external edit.** They are keyed by path and cleared only on a session change, so an edited file gets a fresh thumbnail only after a rescan. The disk cache is not affected (its key includes size and mtime).
- **RAW files show a placeholder tile.** `thumbnail::generate` supports JPEG and PNG only. Use the embedded preview once step 5 (RAW preview) lands.
- **Rating and tag badges are missing (LST-02).** Only the decision badge exists; add the others in Phase C step 7 when ratings and tags exist.
- **Cold thumbnail generation of large JPEGs is slow** (about 2 minutes for 5,000 files of 12 MP, measured). The `image` crate decodes at full size. A DCT-scaled decode would need a new dependency, so it needs a justification first.

## From the filters (Phase C step 8, PR #16)

- **The left panel's filter section does not scroll.** The panel is a fixed 260 px wide, full-height column with no overflow handling. In a short window, many or long tag names can push "Clear filters", the counters and the error messages off screen with no way to reach them. Tag buttons are capped at 220 px wide, but the row can still grow tall. Fix: make the left panel scrollable, or cap the number of tag rows and move the rest into a dropdown. Found in `ui/src/left_panel.rs`.

## From the operation journal and Copy (Phase D step 9b, PR #19)

- **Two Sortie instances can interfere.** `recover_interrupted` runs at every startup and assumes no other process is mid-run. A second instance could mark the first one's in-flight operations as failed and flip its run to cancelled. Fix: record an owner (pid or session id) on each run, or hold a lock while a run is live. Found in `core/src/journal/recover.rs`.
- **Closing the panel mid-run.** Escape cancels the copy without a prompt and discards the result. A large file keeps copying in the background, and a reopened panel shows Idle, so Run or Undo can overlap the old job. Fix: confirm before closing, or keep the run attached to the window. Found in `ui/src/process_panel.rs`.
- **A hard crash mid-copy can leave a partial file.** Recovery never trashes a file it cannot prove it created, so the partial destination stays and the op is marked failed. Fix: journal a "created" state after `create_new` succeeds, so recovery can safely remove only files it provably made.
- **`OsTrash` is untested against the real trash.** Tests use a fake. Fix: try Undo by hand on Windows, macOS and Linux, including external drives.
- **Run, Cancel and Undo were not seen working in a window**, and the Process panel has no UI tests (including the plan-generation guard).
- **Copies keep the source's modified time but not its permissions**, and the destination folder is not fsynced.

## From Move and Organize in place (Phase D step 9c, PR #20)

- **Same-filesystem move has a small overwrite race on filesystems without hard links.** The no-replace rename uses a hard link then unlink; where hard links are unsupported (FAT, exFAT) it falls back to an exists-check plus `rename`, which replaces a file that appears in between. Fix: `renameat2` with `RENAME_NOREPLACE` on Linux and `MoveFileEx` without `REPLACE_EXISTING` on Windows, which needs a design decision because it needs `unsafe` or a new dependency. Found in `core/src/journal/mv.rs` (`rename_without_replacing`).
- **Undo of a move does not verify the file's content.** Renames are journaled with a zero hash, so undo cannot tell that the file at the destination was replaced after the move, and would move an unrelated file back. Fix: store a real size and hash (or size and mtime) for renames and compare before undoing. Same zero hash in `recover_move`. Found in `core/src/journal/undo.rs` (`undo_move`).
- **Undo of a cross-device move can discard later edits.** It copies the file back and then trashes the moved file, without checking whether it changed since the move. The edited version only survives in the OS trash. Fix: verify against the journaled hash before trashing, and report instead of trashing when it differs. The original of a cross-device move also stays in the OS trash after undo.
- **The file grid and the Process panel's items are not refreshed after a move or undo.** After a Move or Organize run the panel disables Run until the folder is reopened, and the main grid keeps listing the old paths. Fix: re-scan the source folder after a move run or undo and rebuild the panel's items. Found in `ui/src/process_panel.rs` and `workspace.rs`.
- **The run result and progress text follow the current strategy, not the run's.** Changing the strategy while a finished report is showing relabels "moved" as "copied". Fix: store the strategy in `RunStatus`. Found in `ui/src/process_panel.rs`.
- **The cross-device move path was only tested through an injected rename error**, not on two real filesystems, and Move, Organize and their undo were not run by hand in a window.
- **A symlink cannot be moved across filesystems** and is reported as a per-file error; decide whether that should instead recreate the link.

## From Rejected files (Phase D step 9d)

- **Copy also moves rejected files by default.** `move_rejected` is on for every strategy, so a Copy run relocates rejects out of the source folder. The preview lists them as moves, but a user who chose Copy may not expect it. Decide whether the default should depend on the strategy. Found in `core/src/plan/mod.rs`.
- **The Process header counts rejects from the session, not the plan.** Files already in `_rejected` or vanished are counted although the plan skips them. Fix: build the count from the `OperationPlan`. Found in `ui/src/process_panel.rs`.
- **Reject moves were not run by hand in a window.**

## From the comment removal (PR #18)

- **Magic numbers lost their explanations.** Stripping comments left unexplained constants: `8 + 2 + 12 + 8` and the TIFF test bytes in `core/src/preview/raw.rs` and `decode.rs`, and the civil-date arithmetic in `format.rs` and `plan/date.rs`. Fix: named constants or helper functions, as CLAUDE.md asks.

## From XMP sidecars (Phase D step 9e)

- **Existing sidecars next to moved sources are not moved along.** A Move or Organize run merges the source's `<name>.xmp` into the new sidecar at the destination but leaves the old one in the source folder. Files with no rating, label or tags get no new sidecar, so their existing sidecar is left behind too. Fix: plan a move of the old sidecar, with undo.
- **Embedded XMP is untouched.** Only sidecars are written, so tags are not visible to tools that read metadata inside the image. Embedded XMP/IPTC is deferred (see CLAUDE.md open decisions).
- **The sidecar format was not checked against Lightroom, digiKam or darktable**, and sidecars were not written or undone by hand in a window.
- **Sidecar backups are never cleaned up.** Files in `sidecar-backups` next to the database stay after undo of later runs and after the journal is pruned. Fix: remove a backup once its run can no longer be undone.
- **A crash while writing a sidecar can leave a hidden `.<name>.sortie-<id>.tmp` file** next to the target. Recovery marks the op failed and deliberately deletes nothing.
- **Two items whose sidecar names clash with a planned media file name** (a media file called `x.xmp`) are not detected at plan time; execution refuses to overwrite and reports a failure.
- **Merging never clears.** A removed tag, a rating set back to zero or a label set back to none does not clear the value already in an existing sidecar, and the reject marker (rating -1) is not written or removed.
- **Sidecar problems are listed under skipped** while the media file's own operation still runs.
- **Sidecar targets are matched case-sensitively and ownership is not checked.** A `A.XMP` on a case-sensitive disk is not seen as the target, and a sidecar owned by another user is merged as long as it can be read and replaced.
- **A nested `rdf:Description` is left as it is.** Only top-level descriptions have their rating, label and subject merged.

## From the UI test layout review

- **Test-only code sits in production modules.** `TrashChoice::Folder`, its panicking `current()` and the `#[cfg(test)]` accessors in `ui/src/workspace.rs` (`shortcut_help_open`, `process`) exist only for the UI tests. Fix: hold the trash as an injected `Arc<dyn Trash>` global (the app installs `OsTrash`, tests install a folder-backed fake) so the `cfg(test)` branches in `ui/src/trash.rs` can go. Do it as its own change, then update the `TrashChoice::Folder` mention in CLAUDE.md.
