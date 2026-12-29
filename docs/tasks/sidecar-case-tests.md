# Task: sidecar-case-tests — Return the on-disk sidecar name on case-insensitive filesystems

## Goal

`existing_sidecar_path` returns the sidecar's name as stored on disk on every platform, so the two letter-case tests pass on macOS and Windows.

## May touch

- `core/src/xmp/mod.rs`

## Must not touch

- Journal, undo, plan rules, `ui/`, `Cargo.toml` / `Cargo.lock`

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] No new file operation; this only reads a directory
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- The two tests pass on Ubuntu, macOS and Windows in CI
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
