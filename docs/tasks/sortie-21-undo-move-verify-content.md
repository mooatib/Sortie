# Task: sortie-21-undo-move-verify-content

## Goal

Undo of a move verifies that the file at the destination is still the one that was moved. Moves and recovered moves are journaled with a real size and hash instead of a zero hash, and undo refuses with a per-file problem when the file was replaced or modified.

## May touch

- `core/src/journal/copy.rs`, `mv.rs`, `undo.rs`, `recover.rs`, `tests.rs`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- `ui/`, `app/`

## Dependencies

None.

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable
- [x] Journaled and undoable (undo tests included)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Symlinks (hashed by link target), permission errors, vanishing files and non-UTF-8 paths handled (`Path`/`OsStr`)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- Undo after replacement is refused and tested
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
