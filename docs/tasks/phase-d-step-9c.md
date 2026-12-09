# Task: phase-d-step-9c

## Goal

Move and Organize in place, with undo (Phase D step 9c). The Run button of the Process panel
works for all three strategies. A move is a same-filesystem `rename`; across filesystems it is
copy, verify, then the original goes to the OS trash. Undo moves files back and refuses (and
reports) any file whose original location is now occupied.

## Design

- No schema change: `journal_ops.kind` is free text, so `JournalKind::Move` ("move") is added and
  `begin_run` writes the plan's real operation kinds; the run kind is `move` when the plan has moves.
- Core, `crates/sortie-core/src/journal/`:
  - `mv.rs`: `move_file(source, destination, &dyn Trash) -> Result<MoveOutcome, MoveError>`.
    Refuses when the destination exists (no overwrite). Tries `rename`; on `CrossesDevices` copies
    with `copy_file` (create_new, verify size and hash), then trashes the original. A symlink
    cannot be moved across filesystems. If the copy is verified but the original cannot be
    trashed, both files stay and the op is reported failed.
  - `run.rs`: `execute` gets a `&dyn Trash` and runs Move ops; the `MoveNotSupported` error goes away.
  - `undo.rs`: a done Move is undone with `move_file(destination, source)`; refuses when the
    original location is occupied or the moved file is gone.
  - `recover.rs`: a started Move is done when only the destination exists, failed (nothing lost,
    nothing deleted) in the other cases.
- UI: `process_panel.rs` enables Run for Move and Organize, wording of the progress line and
  result follows the strategy, and the undo report says files were restored.
- Tests (tempfile, fake trash): same-fs move and undo, organize in place and undo, existing
  destination never overwritten, undo refuses occupied original, undo after the moved file is
  gone, cross-device path through a failing-rename seam, recovery cases, vanished source,
  non-UTF-8 name (unix), run kind recorded.

## May touch

- `crates/sortie-core/src/journal/**`, `crates/sortie-core/src/lib.rs` (re-exports)
- `crates/sortie-ui/src/process_panel.rs`, `crates/sortie-ui/src/workspace.rs` only if the
  `execute` signature requires it
- `docs/tasks/phase-d-step-9c.md`

## Must not touch

- `plan/**`, `db/**` (no schema change), `session.rs`, `Cargo.toml` / `Cargo.lock`
- GPUI pin

Overlap check: no other open task worktree (only the stale 9b one is merged).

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
- [ ] No comments anywhere

## Done when

- New core logic has unit tests; new file operations have undo tests
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
