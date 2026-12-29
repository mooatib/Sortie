# Task: sortie-54

## Goal

SORTIE-54. After a filter that matches no files, choosing a filter that does match selects a file again, so Photo view shows the photo and the filmstrip.

## May touch

- `ui/src/file_list.rs`
- `ui/src/tests/`
- `docs/tasks/sortie-54.md`

## Must not touch

- `core/`
- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (unchanged)
- [x] Journaled and undoable (unchanged)
- [x] No overwrite, no permanent delete (unchanged)
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (unchanged)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- A `#[gpui::test]` goes from an empty filter to a non-empty one and finds the first visible file selected and on screen
- fmt, clippy, test and build pass
