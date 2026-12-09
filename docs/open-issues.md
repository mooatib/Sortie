# Open issues

Known problems and deliberate gaps that are not fixed yet. Remove an entry when its fix lands.

## From the code review of the folder list (Step 1, PR #4)

- **Superseded scans keep running.** Starting a new scan bumps the generation, but the old scan still walks its whole tree on a background thread and its result is thrown away. Fix: pass a cancel flag into `sortie-core`'s `scan` and check it in the walk loop. Needs a design decision on the flag's type and where it lives. Found in `crates/sortie-ui/src/workspace.rs` (`start_scan`).
- **Sorting runs on the UI thread.** `FileListView::sort_by` sorts every entry on the UI thread on each header click, which CLAUDE.md forbids for blocking work. The Type sort also allocates a `String` per comparison (`extension_lossy` in `file_entry.rs`, called from `sort.rs`). Fix: move the sort to the background executor, or compare extensions without allocating. The current comment in `file_list.rs` records the opposite decision, so the decision itself needs revisiting first.

## From RAW preview (Phase B step 5, PR #11)

- **RAW preview is untested on real files.** Only synthetic DNG and RAF fixtures were used, and the app was not run in a window. Fix: open real DNG and RAF files from several cameras (and a lossy-compressed DNG) in the viewer and confirm the preview, orientation and speed. Found in `crates/sortie-core/src/preview/raw.rs`.
- **DNG orientation can be applied twice.** When an embedded JPEG has no EXIF Orientation tag, the DNG's IFD0 orientation is applied. A preview that was already rotated upright and carries no tag would be rotated again. Fix: confirm against real DNGs which cameras do this, then decide whether to drop the fallback. Found in `crates/sortie-core/src/preview/decode.rs` and `raw.rs` (`jpeg_has_exif_orientation`).
- **Stale comment in the viewer.** The `Status::NoPreview` comment in `crates/sortie-ui/src/viewer.rs` still says "no decoder yet (RAW, video, other)". RAW is now partly supported (DNG and RAF only). Fix: reword it; left out of PR #11 to stay inside its scope.

## From the code review of the thumbnail grid (Step 6, PR #12)

- **Scroll is not re-anchored when the column count changes.** `record_grid_width` updates `columns` but the grid scroll is in whole rows, so after a resize the selected tile can leave the viewport until the next arrow key. Fix: scroll to the selected position after changing `columns`. Found in `crates/sortie-ui/src/file_list.rs`.
- **A failed thumbnail stays a placeholder until the next scan.** Every `ThumbnailError`, including a transient `Io` one (locked file, network blip), goes into `thumbs_failed`, which only `reset_thumbnails` clears. Retrying `Io` errors naively would loop on vanished files, so it needs a retry limit or backoff. Also keep the error value instead of `()` in `ThumbResult` (it is only logged to stderr today).
- **The in-flight cap is not enforced across session switches.** `reset_thumbnails` clears `thumbs_in_flight` while old jobs still run, so up to 6 stale plus 6 new jobs can run at once. Fix: a separate running-jobs counter that is not cleared on reset. `thumb_keys` also keeps paths the LRU already evicted until the next reset.
- **The grid header has no Type sort**, and its Size and Modified cells use arbitrary widths (a cut-off "Modified" label is likely). Fix: reuse the list-mode header cells or confirm the omission.
- **In-memory thumbnails go stale after an external edit.** They are keyed by path and cleared only on a session change, so an edited file gets a fresh thumbnail only after a rescan. The disk cache is not affected (its key includes size and mtime).
- **RAW files show a placeholder tile.** `thumbnail::generate` supports JPEG and PNG only. Use the embedded preview once step 5 (RAW preview) lands.
- **Rating and tag badges are missing (LST-02).** Only the decision badge exists; add the others in Phase C step 7 when ratings and tags exist.
- **Cold thumbnail generation of large JPEGs is slow** (about 2 minutes for 5,000 files of 12 MP, measured). The `image` crate decodes at full size. A DCT-scaled decode would need a new dependency, so it needs a justification first.

## From the filters (Phase C step 8, PR #16)

- **The left panel's filter section does not scroll.** The panel is a fixed 260 px wide, full-height column with no overflow handling. In a short window, many or long tag names can push "Clear filters", the counters and the error messages off screen with no way to reach them. Tag buttons are capped at 220 px wide, but the row can still grow tall. Fix: make the left panel scrollable, or cap the number of tag rows and move the rest into a dropdown. Found in `crates/sortie-ui/src/left_panel.rs`.
