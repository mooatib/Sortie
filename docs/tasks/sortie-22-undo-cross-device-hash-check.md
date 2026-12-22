# Task: sortie-22-undo-cross-device-hash-check

## Goal

Undo of a move whose journal row carries a real hash (a cross-device move) refuses and reports instead of copying back and trashing the moved file when that file changed since the move. Plane SORTIE-22.

## May touch

- `core/src/journal/undo.rs`, `core/src/journal/tests.rs`
- `docs/open-issues.md`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Same-device rename hashing (SORTIE-21 owns it)

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable
- [x] Journaled and undoable (undo tests included)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (`Path`/`OsStr`)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- A modified moved file is left in place and reported; an unmodified one is still undone
- fmt, clippy, test, build pass
