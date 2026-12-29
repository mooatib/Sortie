# Task: sortie-17 — Verify OsTrash against a real trash

## Goal

`OsTrash` trash and restore are exercised against a real freedesktop trash on Linux, bugs found are fixed, and `docs/open-issues.md` states exactly what was and was not verified. Windows, macOS and physical external drives cannot be verified on this machine and stay open.

## May touch

- `core/src/journal/trash.rs` (only to fix a reproduced bug, with a regression test on a fake or `tempfile`)
- `docs/open-issues.md` (only the `OsTrash` entry)

## Must not touch

- The user's real trash at `~/.local/share/Trash`: run every manual check with `XDG_DATA_HOME` pointing into the scratchpad, on throwaway files
- Committed tests that use the real OS trash
- `core/src/journal/mv.rs`, `Cargo.toml` / `Cargo.lock`, `ui/`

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

- A throwaway harness outside the repo drives `OsTrash` for: ordinary file, non-UTF-8 name, two files with the same original path, restore when the original path is occupied (must not overwrite), and a file on another mount (`/dev/shm`) as a stand-in for an external drive
- The PR lists each scenario with its observed result
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
