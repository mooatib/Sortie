# Task: sortie-38-sidecar-problems-reporting

## Goal

Sidecar problems found while planning (unreadable, linked, malformed or shared sidecars) are listed in their own `sidecar_problems` group and section, not under skipped, since the media operation still runs.

## May touch

- `core/src/plan/mod.rs`, `plan/sidecar.rs`, `plan/tests.rs`
- `ui/src/process_panel.rs`, `ui/src/i18n.rs`
- `docs/open-issues.md`, this spec

## Must not touch

- Schema/migrations, unless this task is the one that owns them
- `Cargo.toml` / `Cargo.lock` (unless listed under "Dependencies")
- Journal/undo core, unless listed above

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

- New core logic has unit tests; new file operations have undo tests
- New UI actions/flows have `#[gpui::test]` coverage
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
