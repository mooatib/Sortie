# Task: sortie-47 — "Database is locked" on first launch

## Goal

A first launch with a new profile and a folder argument never fails with "database is locked". The database is opened, configured and migrated once at startup, before startup recovery or the folder scan can use it. The likely cause (concurrent create and WAL switch ignoring the busy timeout) is unconfirmed: reproduce it in a test first.

## May touch

- `core/src/db/mod.rs`
- `ui/src/workspace.rs` (startup and `scan` only), `ui/src/lib.rs`, `app/src/main.rs` if needed
- `ui/src/tests/` (new file plus its `mod` line)

## Must not touch

- Database schema and migrations content
- `ui/src/process_panel.rs`, `ui/src/right_panel.rs`, `ui/src/file_list.rs`, `core/src/journal/`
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

- A test that fails before the fix (many concurrent first opens of a fresh database) and passes after
- Opening the database stays off the UI thread
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
