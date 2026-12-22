# Task: sortie-14-instance-lock

## Goal

Two Sortie instances must not interfere: startup recovery of interrupted runs only happens in the instance that holds an exclusive advisory lock next to the database, held for the life of the window. A second instance skips recovery.

## May touch

- `core/src/journal/instance_lock.rs`, `core/src/journal/mod.rs`, `core/src/lib.rs`
- `ui/src/workspace.rs`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- `recover.rs` and the undo/run journal logic

## Dependencies

None (uses `std::fs::File::try_lock`, stable since Rust 1.89).

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (no new mutating op)
- [x] Journaled and undoable (no new op type)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread (lock taken on the background executor)
- [x] Filesystem tests use `tempfile`
- [x] Paths use `Path`/`OsString`
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- fmt, clippy, test, build pass
