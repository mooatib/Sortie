# Task: <name>

Used by /task: `scripts/wt.sh <name>` creates the worktree first; then copy this file to
`docs/tasks/<name>.md` inside the worktree and fill it in.

## Goal

One or two sentences: what should work when this task is done.

## May touch

- `core/...`, `ui/...`, `app/...`

## Must not touch

- Schema/migrations, unless this task is the one that owns them
- `Cargo.toml` / `Cargo.lock` (unless listed under "Dependencies")
- Journal/undo core, unless listed above

## Dependencies

New crates needed (with why), or "none".

## Safety checklist (see CLAUDE.md)

- [ ] Mutating ops are planned and previewable
- [ ] Journaled and undoable (undo tests included)
- [ ] No overwrite, no permanent delete
- [ ] No I/O on the UI thread
- [ ] Filesystem tests use `tempfile`, never real user paths
- [ ] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (`Path`/`OsStr`)
- [ ] No `unwrap()`/`expect()` in non-test code

## Done when

- New core logic has unit tests; new file operations have undo tests
- New UI actions/flows have `#[gpui::test]` coverage
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
