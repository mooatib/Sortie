# Task: sortie-20 — No-replace rename without hard links

## Goal

On Linux and macOS a same-filesystem move never replaces a destination that appears at the last moment, including on filesystems without hard links (FAT, exFAT). Use `rustix::fs::renameat_with` with `RenameFlags::NOREPLACE`. Maintainer decision 2026-12-29: rustix on Linux and macOS only; Windows keeps the current behaviour and stays recorded as open. Where the filesystem or kernel rejects the flag, fall back to the current behaviour.

## May touch

- `core/src/journal/mv.rs`, `core/src/journal/tests.rs`
- `core/Cargo.toml`, `Cargo.lock` (only for the rustix `fs` feature)
- `docs/open-issues.md` (only the overwrite-race entry: narrow it to Windows and filesystems rejecting the flag)

## Must not touch

- Journal schema, undo semantics, cross-device copy path
- `ui/`
- Any other entry of `docs/open-issues.md`

## Dependencies

No new crate. Enable the `fs` feature on the existing `rustix` dependency.

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable
- [x] Journaled and undoable (undo tests included)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (`Path`/`OsStr`)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- Existing destination is reported as `AlreadyExists` and left byte-identical; `CrossesDevices` still reaches the cross-device path
- Unit tests for the no-replace rename and for the fallback when the flag is unsupported
- Undo tests still pass
- No `unsafe`
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
