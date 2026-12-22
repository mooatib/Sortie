# Task: sortie-5-grid-scroll-reanchor

## Goal

After the grid column count changes, the grid scrolls to the selected tile so it stays in the viewport without needing another arrow key.

## May touch

- `ui/src/file_list.rs`
- `ui/src/tests/`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (n/a, no file operations)
- [x] Journaled and undoable (n/a)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (n/a)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- `#[gpui::test]` covers a column change with a selection
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
