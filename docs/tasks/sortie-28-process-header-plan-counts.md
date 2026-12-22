# Task: sortie-28-process-header-plan-counts

## Goal

The Process header counts rejects from the operation plan, so rejects already in `_rejected` or vanished are not counted.

## May touch

- `ui/src/process_panel.rs`
- `ui/src/tests/process.rs`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (unchanged, display only)
- [x] Journaled and undoable (unchanged)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- `#[gpui::test]` covers an already-rejected and a vanished reject not being counted
- fmt, clippy, test, build pass
