# Task: sortie-44 — Process preview cuts off the destination path

## Goal

The Process preview shows paths relative to the source folder and the target folder, grouped by destination folder with a count per group, so the destination is always readable.

## May touch

- `ui/src/process_panel.rs`, `ui/src/i18n.rs`
- `core/src/plan/` (pure grouping and relative-path logic with unit tests)
- `core/src/lib.rs` exports
- `ui/src/tests/process.rs` or a new test file plus its `mod` line

## Must not touch

- What the plan does: operations, destinations and collision handling stay identical
- `core/src/journal/`, `ui/src/workspace.rs`, `ui/src/right_panel.rs`, `ui/src/file_list.rs`
- `Cargo.toml` / `Cargo.lock`

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [ ] Mutating ops are planned and previewable
- [ ] Journaled and undoable (undo tests included)
- [ ] No overwrite, no permanent delete
- [ ] No I/O on the UI thread
- [ ] Filesystem tests use `tempfile`, never real user paths
- [ ] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (`Path`/`OsStr`)
- [ ] No `unwrap()`/`expect()` in non-test code

## Done when

- Paths outside both roots are still shown in full
- Non-UTF-8 paths do not panic
- Large plans stay virtualized
- Unit tests for grouping and `#[gpui::test]` coverage of the preview
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
