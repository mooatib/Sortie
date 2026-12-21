# Task: sortie-8-grid-header-type-sort

## Goal

The grid-mode header offers the same sortable columns as list mode, including Type, with shared column widths so no label is cut off.

## May touch

- `ui/src/file_list.rs`, `ui/src/tests/`, `docs/open-issues.md`

## Must not touch

- Schema/migrations, `Cargo.toml` / `Cargo.lock`, journal/undo core

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] No file operations are added or changed
- [x] No I/O on the UI thread
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- `#[gpui::test]` covers the grid header
- fmt, clippy, test and build all pass
