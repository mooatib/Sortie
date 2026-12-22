# Task: sortie-9-stale-thumbnails

## Goal

An in-memory thumbnail is reused only while the file's size and modified time match the ones it was generated from. When they differ, the thumbnail is regenerated and the old image is released. Closes the open-issues entry "In-memory thumbnails go stale after an external edit".

## May touch

- `core/src/thumbnail/mod.rs` (new `ThumbStamp` type and unit tests)
- `ui/src/file_list.rs` (thumbnail bookkeeping only)
- `docs/open-issues.md` (remove the resolved entry)

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core
- Thumbnail retry, in-flight cap, RAW, JPEG decode logic (other open tasks)

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (no file mutations)
- [x] Journaled and undoable (no new operation type)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread (generation stays on the background executor)
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (`Path`/`OsStr`)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- New core logic has unit tests
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
