# Task: sortie-16-journal-created-state

## Goal

Journal a `created` state right after a copy's `create_new` succeeds, so startup recovery can remove a partial destination file it provably made instead of leaving it behind.

## May touch

- `core/src/journal/copy.rs`, `model.rs`, `mod.rs`, `run.rs`, `recover.rs`, `tests.rs`
- `docs/open-issues.md`

## Must not touch

- Schema/migrations (state is a free TEXT column)
- `Cargo.toml` / `Cargo.lock`
- `undo.rs`, `ui/`, `app/`

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (unchanged)
- [x] Journaled and undoable (recovery tests included; undo unchanged)
- [x] No overwrite, no permanent delete (only a file this run created and could verify as mismatching its readable source is removed; unverifiable files are kept)
- [x] No I/O on the UI thread (unchanged)
- [x] Filesystem tests use `tempfile`
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- fmt, clippy, test, build pass
