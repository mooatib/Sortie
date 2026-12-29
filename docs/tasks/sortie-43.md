# Task: sortie-43 — Right panel does not scroll

## Goal

At the default 1200 x 780 window every metadata field is reachable: the right panel scrolls, tags sit at the top, camera settings (exposure, aperture, focal length, ISO) are on one line.

## May touch

- `ui/src/right_panel.rs`, `ui/src/tag_input.rs`, `ui/src/i18n.rs`
- `ui/src/tests/layout.rs` or a new test file plus its `mod` line

## Must not touch

- `ui/src/workspace.rs` beyond the minimum needed to hold a scroll handle
- `ui/src/process_panel.rs`, `ui/src/file_list.rs`, `core/`
- `Cargo.toml` / `Cargo.lock`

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

- `#[gpui::test]` at 1200 x 780 showing the last metadata field can be brought into view and does not overlap the tag box
- Selecting another file resets the panel scroll to the top
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
