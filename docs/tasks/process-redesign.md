# Task: process-redesign

## Goal

SORTIE-49. The Process screen has its settings on the left and the plan, grouped by destination folder, on the right. One summary sits beside a button that names the action, such as "Move 5 files".

## Decisions

- The header sentence with its own counts is removed. Every count comes from the plan and appears once, in the footer.
- Counts of zero are left out of the summary.
- While no target folder is chosen, "Choose folder…" is the primary button. Once a plan can run, the run button is.
- Run and undo failures use `error`. Things left alone or skipped use `warning`.
- Settings are dimmed while a run or undo is in progress. They already ignored clicks then.
- `check_column` moves to `controls.rs`, and `checkbox` is new there.

## May touch

- `ui/src/process_panel.rs`, `ui/src/controls.rs`, `ui/src/folder_menu.rs` (moved helper only)
- `ui/src/i18n.rs`, `ui/src/theme.rs` (tests only), `ui/src/tests/`

## Must not touch

- `core/`: the plan, the journal and undo stay identical
- `Cargo.toml` / `Cargo.lock`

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

- The plan stays virtualized, and the run button stays on screen in a small window
- `#[gpui::test]` coverage of the layout, the button label and the summary
- fmt, clippy, test and build pass
