# Task: sortie-34-sidecar-backup-cleanup

## Goal

Backups in `sidecar-backups` that no journal operation can still use for an undo are moved to the OS trash after a run finishes and after an undo.

## May touch

- `core/src/journal/backups.rs` (new), `core/src/journal/mod.rs` (module and re-export only), `core/src/journal/tests.rs` (appended tests), `core/src/lib.rs` (re-export only)
- `ui/src/process_panel.rs` (call the sweep on the background thread)
- `docs/open-issues.md` (remove the fixed item)

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Existing journal run/undo logic

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (only app-owned backup copies are touched)
- [x] Journaled and undoable: a backup is only swept when no Planned, Started, Done or UndoFailed op references it, so nothing undoable is lost
- [x] No overwrite, no permanent delete (backups go to the trash)
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`
- [x] Missing folder, subfolders and non-UTF-8 paths handled (`Path`/`PathBuf`)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- fmt, clippy, test, build pass
