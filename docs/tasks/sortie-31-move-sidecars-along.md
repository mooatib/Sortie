# Task: sortie-31-move-sidecars-along

## Goal

When a Move, Organize in place or reject run moves a media file, its existing `<name>.xmp` sidecar moves with it. A merged sidecar is written over the moved file; a file with nothing to write keeps its old sidecar content. Planned, journaled and undone with the run.

## May touch

- `core/src/plan/`, `core/src/journal/`, `docs/open-issues.md`

## Must not touch

- Schema/migrations (the journal kind is free text), `Cargo.toml` / `Cargo.lock`, `ui/`

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (`OperationPlan.sidecar_moves`)
- [x] Journaled and undoable (`JournalKind::SidecarMove`, undone like a move)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread (core only)
- [x] Filesystem tests use `tempfile`
- [x] Symlinked sidecars are skipped, non-UTF-8 handled via `Path`
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- fmt, clippy, test, build pass
