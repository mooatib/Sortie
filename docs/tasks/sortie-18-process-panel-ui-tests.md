# Task: sortie-18-process-panel-ui-tests

## Goal

The Process panel's Run, Cancel and Undo flows and its plan-generation guard are covered by `#[gpui::test]` tests that drive them by keystroke and click, using temp dirs and the folder trash only. Plane item SORTIE-18.

## May touch

- `ui/src/tests/process.rs`, `ui/src/tests/mod.rs`
- `ui/src/process_panel.rs` (debug selectors on buttons, and fixes for bugs the tests reveal)
- `docs/open-issues.md` (remove the covered item), `docs/tasks/sortie-18-process-panel-ui-tests.md`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core
- Close-mid-run behaviour (owned by SORTIE-15), instance lock (SORTIE-14)

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (unchanged)
- [x] Journaled and undoable (existing undo test kept, more added)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread (unchanged)
- [x] Filesystem tests use `tempfile`, never real user paths; `TrashChoice::Folder` only
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (unchanged)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- Tests for Run, Cancel, Undo, and the stale-plan guard pass
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
