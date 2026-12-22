# Task: sortie-15-process-panel-close-mid-run

## Goal

Closing the Process panel (Escape or the close button) while a run or undo is in progress no longer discards it. The panel stays open and shows a notice until the run has finished or been cancelled and stopped.

## May touch

- `ui/src/process_panel.rs`, `ui/src/i18n.rs`, `ui/src/tests/process.rs`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (unchanged)
- [x] Journaled and undoable (unchanged)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (unchanged)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- A `#[gpui::test]` drives Escape mid-run and after the run
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
