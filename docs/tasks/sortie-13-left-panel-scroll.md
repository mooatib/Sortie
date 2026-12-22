# Task: sortie-13-left-panel-scroll

## Goal

The left panel scrolls vertically so Clear filters, counters and error messages stay reachable in a short window. Plane item SORTIE-13.

## May touch

- `ui/src/left_panel.rs`
- `docs/open-issues.md`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (n/a, no mutation)
- [x] Journaled and undoable (n/a)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`
- [x] Paths handled with `Path`/`OsStr`
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- fmt, clippy, test, build pass
