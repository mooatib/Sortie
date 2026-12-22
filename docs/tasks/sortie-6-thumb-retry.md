# Task: sortie-6-thumb-retry

## Goal

A thumbnail that fails with a transient I/O error is retried with exponential backoff and a retry limit, instead of staying a placeholder until the next scan. Permanent errors and vanished files fail immediately. The error value is kept in `ThumbResult` instead of `()`.

## May touch

- `core/src/thumbnail/` (new `failures.rs`, new `InvalidBuffer` error variant)
- `ui/src/file_list.rs`: only the thumbnail failure tracking (`thumbs_failed`, `finish_thumbnail`, `make_thumbnail`, `ThumbResult`)

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core
- Scan, sort, scroll or grid layout code in `file_list.rs` (other open tasks)

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (no mutating ops)
- [x] Journaled and undoable (no file operations)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Vanishing files handled (NotFound is permanent, retries are bounded)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- Unit tests for the failure tracker
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
