# Task: phase-d-step-9d

## Goal

Rejected files (PRC-03). The Process plan can also move every file marked Reject into a
`_rejected` folder inside the source folder, whatever the output strategy. The moves are
previewed with the rest of the plan, journaled, and undone with the run. Nothing is deleted.

## Design

- Decision: `_rejected` lives directly inside the source folder (`<root>/_rejected/<file name>`),
  flat (no folder pattern). Update the open question in
  `docs/Sortie — Product Definition & Functional Scope.md` and `docs/implementation-plan.md`.
- Core, `crates/sortie-core/src/plan/`:
  - `reject_items(rows, date_of) -> Vec<PlanItem>` next to `keep_items`.
  - `build_plan` gets a `rejects: &[PlanItem]` parameter (update all callers and tests). Reject
    moves are `OpKind::Move`, planned after the kept items, sharing the same collision claims so
    a name is never planned twice; collisions get a suffix; `_rejected` is created via
    `dirs_to_create`; a file already inside `_rejected` is skipped as `AlreadyAtDestination`.
    Rejects with no `_rejected`-relevant settings are unaffected by strategy and target
    (so Copy with no target still errors `NoTarget` only when there are kept items to copy:
    keep the existing `NoTarget` behaviour when the strategy needs a target, no change there).
  - `OutputSettings` gets `move_rejected: bool`, default true. When false, rejects are ignored.
  - No journal change: ops are ordinary Move ops, so run, undo and recovery already work.
    Add tests proving it end to end (plan, execute, undo with tempfile).
- UI, `crates/sortie-ui`: `workspace.rs` passes reject items to `ProcessPanel::new`;
  `process_panel.rs` adds a toggle button "Move rejected to _rejected" (on by default) that
  replans, includes rejects in the item count line, and sets `sources_moved` when the plan
  contains any Move (not only when the strategy is not Copy). Fix the header text that says
  Move is preview only.
- Tests (tempfile): rejects planned into `<root>/_rejected`, collision suffix with a kept file
  and between two rejects, already-in-`_rejected` skipped, toggle off gives no reject ops,
  Copy strategy plus rejects gives mixed plan, execute then undo restores the reject to its
  original place, undo refuses when the original place is occupied, vanished reject skipped,
  non-UTF-8 name (unix).

## May touch

- `crates/sortie-core/src/plan/**`, `crates/sortie-core/src/lib.rs` (re-exports),
  `crates/sortie-core/src/journal/tests.rs` (new end-to-end tests only)
- `crates/sortie-ui/src/process_panel.rs`, `crates/sortie-ui/src/workspace.rs`
- `docs/implementation-plan.md`, `docs/Sortie — Product Definition & Functional Scope.md`,
  `docs/open-issues.md`, `docs/tasks/phase-d-step-9d.md`

## Must not touch

- `db/**` (no schema change), journal/undo core logic, `session.rs`, `Cargo.toml` / `Cargo.lock`
- GPUI pin

Overlap check: no other open task worktree (`git worktree list` shows only the source checkout).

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
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
