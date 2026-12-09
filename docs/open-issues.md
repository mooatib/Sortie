# Open issues

Known problems and deliberate gaps that are not fixed yet. Remove an entry when its fix lands.

## From the code review of the folder list (Step 1, PR #4)

- **Superseded scans keep running.** Starting a new scan bumps the generation, but the old scan still walks its whole tree on a background thread and its result is thrown away. Fix: pass a cancel flag into `sortie-core`'s `scan` and check it in the walk loop. Needs a design decision on the flag's type and where it lives. Found in `crates/sortie-ui/src/workspace.rs` (`start_scan`).
- **Sorting runs on the UI thread.** `FileListView::sort_by` sorts every entry on the UI thread on each header click, which CLAUDE.md forbids for blocking work. The Type sort also allocates a `String` per comparison (`extension_lossy` in `file_entry.rs`, called from `sort.rs`). Fix: move the sort to the background executor, or compare extensions without allocating. The current comment in `file_list.rs` records the opposite decision, so the decision itself needs revisiting first.

## From RAW preview (Phase B step 5, PR #11)

- **RAW preview is untested on real files.** Only synthetic DNG and RAF fixtures were used, and the app was not run in a window. Fix: open real DNG and RAF files from several cameras (and a lossy-compressed DNG) in the viewer and confirm the preview, orientation and speed. Found in `crates/sortie-core/src/preview/raw.rs`.
- **DNG orientation can be applied twice.** When an embedded JPEG has no EXIF Orientation tag, the DNG's IFD0 orientation is applied. A preview that was already rotated upright and carries no tag would be rotated again. Fix: confirm against real DNGs which cameras do this, then decide whether to drop the fallback. Found in `crates/sortie-core/src/preview/decode.rs` and `raw.rs` (`jpeg_has_exif_orientation`).
- **Stale comment in the viewer.** The `Status::NoPreview` comment in `crates/sortie-ui/src/viewer.rs` still says "no decoder yet (RAW, video, other)". RAW is now partly supported (DNG and RAF only). Fix: reword it; left out of PR #11 to stay inside its scope.
