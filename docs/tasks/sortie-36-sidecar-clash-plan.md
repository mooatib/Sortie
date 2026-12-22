# Task: sortie-36-sidecar-clash-plan

## Goal

When a planned sidecar path equals the destination of another planned media file (a media file called `x.xmp`), the plan skips that sidecar with an explicit reason instead of letting execution fail.

## May touch

- `core/src/plan/`
- `docs/open-issues.md`

## Must not touch

- Schema/migrations, `Cargo.toml` / `Cargo.lock`, journal/undo core

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable
- [x] Journaled and undoable (no new operation type)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`
- [x] Paths use `Path`/`OsStr`
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- fmt, clippy, test, build all pass
