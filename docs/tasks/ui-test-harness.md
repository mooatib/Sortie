# Task: ui-test-harness

## Goal

Add a headless GPUI test harness to `sortie-ui` and a first set of interaction tests that drive the
window by keystroke and action: selection, decisions and tags saved to the DB, the shortcut overlay,
the process panel open/close, and a copy → undo run that never touches the real OS trash. Run and
Undo in the process panel become actions (`secondary-enter`, `secondary-z`). The trash is swappable
per app context so tests use a folder bin. A CLAUDE.md rule requires UI tests for future UI work.

## May touch

- `crates/sortie-ui/Cargo.toml` (dev-dependencies only)
- `crates/sortie-ui/src/lib.rs` (module declaration, key bindings)
- `crates/sortie-ui/src/actions.rs` (`RunProcess`, `UndoLastRun`)
- `crates/sortie-ui/src/trash.rs` (new)
- `crates/sortie-ui/src/process_panel.rs` (actions, trash parameter, debug selector)
- `crates/sortie-ui/src/shortcut_help.rs` (two rows)
- `crates/sortie-ui/src/i18n.rs` (two strings, English and French)
- `crates/sortie-ui/src/workspace.rs` (test accessors only: `shortcut_help_open()`, `process()`)
- `crates/sortie-ui/src/ui_tests/` (new: `mod.rs`, `selection.rs`, `decisions.rs`, `overlays.rs`, `process.rs`)
- `CLAUDE.md` (Definition of done rule)
- `docs/tasks/_template.md` ("Done when" rule)
- `Cargo.lock` (only as a consequence of the dev-dependency feature change)

## Must not touch

- `sortie-core` (only its existing public API is used)
- DB schema and migrations
- `sortie-app`
- CI workflow
- Any other part of `Cargo.toml` or `Cargo.lock` beyond the dev-dependencies

## Dependencies

- `gpui` with `features = ["test-support"]` as a dev-dependency of `sortie-ui`. Needed for
  `#[gpui::test]`, `TestAppContext` and `VisualTestContext`. Already in the workspace; no new crate.
- `tempfile` as a dev-dependency of `sortie-ui`. Already in the workspace; used for fixture folders.

`Cargo.lock` gains 44 packages, all reached only through gpui's `test-support` feature (criterion,
proptest, rand, plotters and their helpers). They are dev-only: none is linked into the app binary.
They lengthen the test build but add no runtime dependency.

Considered and rejected: a separate `sortie-ui-tests` crate (would need the window types to be
public and duplicates the crate layout); a mock trash crate (`TrashChoice::Folder` is enough).

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (unchanged; the run path is the existing planned path)
- [x] Journaled and undoable (the copy → undo test covers the existing undo)
- [x] No overwrite, no permanent delete (`TrashChoice::Folder` refuses to overwrite an existing bin entry)
- [x] No I/O on the UI thread (the trash choice is read on the UI thread and moved into the background task)
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (existing code; not changed)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- New UI actions/flows have `#[gpui::test]` coverage in `crates/sortie-ui/src/ui_tests/`
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace` (11 existing sortie-ui tests and all sortie-core tests still pass)
- `cargo build`
