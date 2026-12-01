# Open issues

Known problems and deliberate gaps that are not fixed yet. Remove an entry when its fix lands.

## From the code review of the folder list (Step 1, PR #4)

- **Superseded scans keep running.** Starting a new scan bumps the generation, but the old scan still walks its whole tree on a background thread and its result is thrown away. Fix: pass a cancel flag into `sortie-core`'s `scan` and check it in the walk loop. Needs a design decision on the flag's type and where it lives. Found in `crates/sortie-ui/src/workspace.rs` (`start_scan`).
- **Sorting runs on the UI thread.** `FileListView::sort_by` sorts every entry on the UI thread on each header click, which CLAUDE.md forbids for blocking work. The Type sort also allocates a `String` per comparison (`extension_lossy` in `file_entry.rs`, called from `sort.rs`). Fix: move the sort to the background executor, or compare extensions without allocating. The current comment in `file_list.rs` records the opposite decision, so the decision itself needs revisiting first.

## Windows check fails on `main` (found while reviewing PR #6)

- **Clippy rejects `chunks_exact` on Windows.** The `windows-latest` check runs `cargo clippy --workspace --all-targets -- -D warnings` and fails at `crates/sortie-core/src/db/path_codec.rs:38` with `chunks_exact` used with a constant chunk size (`chunks_exact_to_as_chunks`). The Ubuntu and macOS checks pass. Fix: replace the call with `as_chunks::<2>().0.iter()`, as clippy suggests, and check that the Windows check goes green. Found on the `main` commit `1aca7fb`, which PR #6 (`step3-viewer-jpeg-png`) builds on, so it blocks that PR's green check until fixed.
