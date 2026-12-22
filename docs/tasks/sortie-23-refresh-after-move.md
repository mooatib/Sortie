# Task: sortie-23-refresh-after-move

## Goal

After a Move or Organize run, and after undoing a run, the main grid and the open Process panel
re-scan the source folder so they list the current paths and the panel rebuilds its plan items.

## May touch

- `ui/src/process_panel.rs`, `ui/src/workspace.rs`, `ui/src/tests/process.rs`
- `docs/open-issues.md` (remove the fixed entry)

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (unchanged)
- [x] Journaled and undoable (unchanged; undo flow covered by a UI test)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread (re-scan runs on the background executor)
- [x] Filesystem tests use `tempfile`
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled by the existing scan
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- `#[gpui::test]` covers grid refresh after a move run and after undo
- fmt, clippy, test and build pass
