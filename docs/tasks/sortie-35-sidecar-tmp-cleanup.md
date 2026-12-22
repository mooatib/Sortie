# Task: sortie-35-sidecar-tmp-cleanup

## Goal

Close the open issue about a hidden `.<name>.sortie-<id>.tmp` left after a crash while writing a sidecar. Crash recovery already removes the op's own temp file (`remove_own_temp` in `core/src/journal/recover.rs`, tested by `recovery_removes_only_its_own_temp_file`), so the entry in `docs/open-issues.md` is stale and is removed.

## May touch

- `docs/open-issues.md`
- `docs/tasks/sortie-35-sidecar-tmp-cleanup.md`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core (no code change needed)

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (no new ops)
- [x] Journaled and undoable (no new ops)
- [x] No overwrite, no permanent delete (only the op's own temp file is removed, already the case)
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`
- [x] Symlinks handled (temp removed only when it is a regular file)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
