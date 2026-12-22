# Task: sortie-41-inject-trash

## Goal

The UI holds the trash as an injected global instead of a test-only enum variant. The app installs `OsTrash`; tests install a folder-backed fake. No `cfg(test)` code remains in `ui/src/trash.rs` or `ui/src/workspace.rs`.

## May touch

- `ui/src/trash.rs`, `ui/src/lib.rs`, `ui/src/process_panel.rs`, `ui/src/workspace.rs`, `ui/src/tests/`
- `app/src/main.rs`
- `CLAUDE.md`, `docs/open-issues.md`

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

- fmt, clippy, test and build pass
