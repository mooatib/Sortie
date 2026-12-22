# Task: sortie-2-sort-off-ui-thread

## Goal

Header-click sorting no longer sorts on the UI thread. The sort order is computed on the background
executor as a permutation and applied to the session when it returns, and the Type sort compares
extensions without allocating. Decision: sorting is background work, per CLAUDE.md.

## May touch

- `core/src/sort.rs`, `core/src/file_entry.rs`, `core/src/session.rs`, `core/src/lib.rs`
- `ui/src/file_list.rs`, `ui/src/workspace.rs` (`apply_scan` only)
- `ui/src/tests/sorting.rs`, `ui/src/tests/mod.rs`
- `docs/open-issues.md` (remove the fixed item)

## Must not touch

- Schema/migrations, `Cargo.toml` / `Cargo.lock`, journal/undo core
- `start_scan` (owned by sortie-1)

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (n/a, no file mutation)
- [x] Journaled and undoable (n/a)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`
- [x] Paths stay `Path`/`OsStr`
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- fmt, clippy, test, build pass
