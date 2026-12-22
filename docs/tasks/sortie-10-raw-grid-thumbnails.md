# Task: sortie-10-raw-grid-thumbnails

## Goal

DNG and RAF files show their embedded preview as the grid thumbnail instead of a placeholder tile.

## May touch

- `core/src/thumbnail/generate.rs`
- `docs/open-issues.md`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core
- `ui/` (the grid already calls `thumbnail_supported` and `thumbnail::load`)

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (none added; read-only)
- [x] Journaled and undoable (no mutations)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread (existing background thumbnail jobs)
- [x] Filesystem tests use `tempfile`
- [x] Vanishing files and non-UTF-8 paths handled (`Path`, Io error mapping)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- Unit tests for RAF thumbnails, orientation, missing and preview-less RAW
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
