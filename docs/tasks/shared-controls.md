# Task: shared-controls

## Goal

Text colours are reduced to four roles (`text`, `text_hover`, `text_muted`, `placeholder`), all
contrast-tested in light and dark. The Process screen, folder menu, tag suggestions and tooltips
use the shared controls in `ui/src/controls.rs` instead of their own styling.

## Decisions

- `text_subtle`, `text_dim`, `text_secondary`, `text_toggle` and `text_tags` become `text_muted`.
- `placeholder` becomes an opaque colour, so its contrast can be tested directly.
- New shared controls: `popup` and `menu_row`. No chip control, because chips are used once.
- A highlighted menu row or active button keeps its highlight while hovered.
- The Process screen keeps its layout and behaviour. Only button styling and greys change.

## May touch

- `ui/src/theme.rs`, `ui/src/controls.rs`
- `ui/src/process_panel.rs`, `folder_menu.rs`, `tag_input.rs` (styling only)
- `ui/src/decision_bar.rs`, `file_list.rs`, `right_panel.rs`, `shortcut_help.rs`, `workspace.rs`
  (colour field names only)
- `ui/src/tests/redesign.rs`

## Must not touch

- `core/`, `app/`, schema and migrations, journal and undo
- `Cargo.toml` / `Cargo.lock`

## Dependencies

None.

## Safety checklist (see CLAUDE.md)

- [x] No file operations, database access or I/O added or changed
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
