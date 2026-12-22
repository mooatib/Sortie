# Task: sortie-39-sidecar-case-ownership

## Goal

Existing sidecar targets are found regardless of letter case (`A.XMP` for `A.jpg`), and a sidecar owned by another user is skipped at plan time instead of merged.

## May touch

- `core/src/xmp/`, `core/src/plan/`, `core/src/lib.rs`
- `core/Cargo.toml`, `Cargo.lock` (rustix)
- `docs/open-issues.md`

## Must not touch

- Schema/migrations
- Journal/undo core

## Dependencies

`rustix` (unix only, features `process`, `std`): safe `geteuid()` without `unsafe`; already in the lockfile transitively.

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable
- [x] Journaled and undoable (no change to execution; the planned path is the existing file)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`
- [x] Symlinks, permission errors, non-UTF-8 paths handled (`Path`/`OsStr`)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- fmt, clippy, test, build pass
