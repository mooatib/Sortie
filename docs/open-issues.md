# Open issues

Known problems and deliberate gaps that are not fixed yet. Remove an entry when its fix lands.

## From the code review of the folder list (Step 1, PR #4)

- **Superseded scans keep running.** Starting a new scan bumps the generation, but the old scan still walks its whole tree on a background thread and its result is thrown away. Fix: pass a cancel flag into `sortie-core`'s `scan` and check it in the walk loop. Needs a design decision on the flag's type and where it lives. Found in `crates/sortie-ui/src/workspace.rs` (`start_scan`).
- **Sorting runs on the UI thread.** `FileListView::sort_by` sorts every entry on the UI thread on each header click, which CLAUDE.md forbids for blocking work. The Type sort also allocates a `String` per comparison (`extension_lossy` in `file_entry.rs`, called from `sort.rs`). Fix: move the sort to the background executor, or compare extensions without allocating. The current comment in `file_list.rs` records the opposite decision, so the decision itself needs revisiting first.
