# Task: sortie-19-copy-perms-fsync

## Goal

Copies made by `copy_file` keep the source's permissions as well as its modified time, and the destination folder is fsynced after the copy so the new entry survives a crash.

## May touch

- `core/src/journal/copy.rs`
- `core/src/journal/tests.rs`
- `docs/open-issues.md`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Undo and recovery logic

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (unchanged)
- [x] Journaled and undoable (unchanged; undo of copies still trashes the destination)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread (unchanged)
- [x] Filesystem tests use `tempfile`
- [x] Permission errors handled; `Path` used throughout
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- Unit tests for permission preservation
- fmt, clippy, test, build pass
