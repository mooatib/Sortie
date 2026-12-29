# Task: sortie-42 — Ratings advance like marks, and marks can be undone

## Goal

1 to 5 mark an undecided file as Keep, set the rating and advance like P. Keep/Reject, ratings, labels and tags can be undone.

## Decisions

- Maintainer, 2026-12-28: 1 to 5 also mark an undecided file as Keep, then advance like P.
- A rating on an already kept or rejected file leaves its decision unchanged and advances too.
- 0 (clear rating) and labels do not change the decision and do not advance.
- One key press is one undo step, including a multi-selection and the Keep implied by a rating.
- Undo history is in memory and cleared when another folder is opened.

## May touch

- `core/src/session.rs`, `core/src/decision.rs`, `core/src/tags.rs`, a new pure module for mark history, `core/src/lib.rs`
- `ui/src/file_list.rs`, `ui/src/workspace.rs` (marking and saving only), `ui/src/actions.rs`, `ui/src/shortcut_help.rs`, `ui/src/i18n.rs`
- `ui/src/tests/`

## Must not touch

- Database schema and migrations
- The operation journal and Process undo
- Startup code in `ui/src/workspace.rs`
- `Cargo.toml` / `Cargo.lock`

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [ ] Undone marks are persisted through the existing save path, with tests
- [ ] No overwrite, no permanent delete
- [ ] No I/O on the UI thread
- [ ] Filesystem tests use `tempfile`, never real user paths
- [ ] No `unwrap()`/`expect()` in non-test code

## Done when

- Unit tests for the history in core
- `#[gpui::test]` tests drive rating and undo by keystroke, including a filtered view and a multi-selection
- Undo does not clash with the Process panel undo or with text undo in the tag box
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
