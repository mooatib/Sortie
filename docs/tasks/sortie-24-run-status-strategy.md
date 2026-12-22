# Task: sortie-24-run-status-strategy

## Goal

The run progress and finished-report text use the strategy the run started with, not the panel's current strategy.

## May touch

- `ui/src/process_panel.rs`, `ui/src/tests/process.rs`, `docs/open-issues.md`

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
- [x] Filesystem tests use `tempfile`
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- `#[gpui::test]` covers changing the strategy after a finished run
- fmt, clippy, test and build pass
