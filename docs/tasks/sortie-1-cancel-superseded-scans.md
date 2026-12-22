# Task: sortie-1-cancel-superseded-scans

## Goal

A superseded folder scan stops walking early instead of finishing its whole tree. `scan` takes the existing `CancelFlag` and returns a result marked `cancelled`; `start_scan` cancels the previous scan's flag.

## May touch

- `core/src/scan.rs`
- `ui/src/workspace.rs`, `ui/src/tests/decisions.rs`
- `docs/open-issues.md`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (no mutation)
- [x] Journaled and undoable (no mutation)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths unchanged
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- Core unit tests for cancellation
- fmt, clippy, test, build pass
