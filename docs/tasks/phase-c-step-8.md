# Task: phase-c-step-8

## Goal

Filters for decision, rating, colour label and tag (FLT-03, FLT-04, Phase C step 8). The
user can narrow the file list by decision (Keep/Reject/Undecided), minimum star rating,
colour label and tag; the filters combine with AND. Pure filter logic lives in core with
unit tests. File type and date filters (FLT-01, FLT-02) are not part of this step.

## Design

- **Core:** new `crates/sortie-core/src/filter.rs`. `Filter` becomes a struct (replaces the
  `Filter` enum in `session.rs`, which is removed): `decision: Option<Decision>`,
  `min_rating: Rating` (0 = any), `label: Option<Label>` (`Some(Label::None)` = unlabelled
  only), `tag: Option<String>` (case-insensitive via `tag_key`). `Default` = show all,
  `is_active()`, `matches(&Row) -> bool` (AND of all set parts), builder-style setters.
  `Session::visible(&Filter)` uses it. Re-export from `lib.rs`.
  `Session::tags_in_use()` (or reuse `tag_suggestions("", usize::MAX)`) feeds the tag picker.
- **UI:** `left_panel.rs` filter section: decision buttons (existing), a minimum-rating row
  (Any, 1+..5), a label row (Any, None, 5 colours), and a tag list (Any + known tags,
  scrollable/limited). Each control sets one part of the filter; active ones highlighted;
  a "Clear filters" button when any is active. `file_list.rs` / `workspace.rs` pass the
  struct through (`set_filter`, `filter()`), and the visible list is refreshed when a row's
  state changes so a row that no longer matches leaves the view (existing auto-advance
  behaviour must keep working). Show "N of M files" when a filter is active.
- Counters stay unfiltered (existing behaviour).

## May touch

- new `crates/sortie-core/src/filter.rs`; `session.rs` (Filter removal, `visible`, tag list),
  `lib.rs`
- `crates/sortie-ui/src/left_panel.rs`, `file_list.rs`, `workspace.rs`, `lib.rs`
  (filter plumbing only)
- `docs/tasks/phase-c-step-8.md`, `docs/implementation-plan.md` (mark status, if tracked)

## Must not touch

- Schema/migrations, `db/**`, `Cargo.toml` / `Cargo.lock`
- Journal/undo core, `preview/**`, `thumbnail/**`, `scan.rs`, `metadata.rs`

## Dependencies

none.

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (n/a: read-only view filter, no state change)
- [x] Journaled and undoable (n/a)
- [x] No overwrite, no permanent delete (no file or DB access)
- [ ] No I/O on the UI thread
- [ ] Filesystem tests use `tempfile`, never real user paths (n/a, pure logic)
- [ ] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (n/a)
- [ ] No `unwrap()`/`expect()` in non-test code

## Tests

- each filter part alone; AND combinations; default matches everything
- rating is "at least"; label None means unlabelled; tag match is case-insensitive
- `Session::visible` with combined filters; empty result; filter after state change

## Done when

- New core logic has unit tests
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
