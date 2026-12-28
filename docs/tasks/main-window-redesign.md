# Task: main-window-redesign

## Goal

SORTIE-48. The photo gets most of the window, and Keep, Reject, ratings, labels, filters and Process are all on screen. Pressing 1 to 5 also keeps an undecided file and moves to the next one (SORTIE-42, first half).

## May touch

- `ui/`: layout, views, strings, shortcuts, tests
- `core/src/session.rs`, `core/src/format.rs`, `core/src/thumbnail/grid.rs`
- `docs/`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core
- The Process screen (SORTIE-49)

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (unchanged)
- [x] Journaled and undoable (unchanged)
- [x] No overwrite, no permanent delete (unchanged)
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (unchanged)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- New actions and buttons have `#[gpui::test]` coverage
- fmt, clippy, test and build pass
