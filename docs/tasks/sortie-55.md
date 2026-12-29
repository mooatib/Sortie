# Task: sortie-55

## Goal

Changing the filter in Grid or List view keeps the selected file on screen, instead of jumping to the top and leaving keys such as P, X or a rating acting on a file that is out of sight (SORTIE-55).

## May touch

- `ui/src/file_list.rs` (`set_filter`, and test-only `debug_selector`s on list rows and grid tiles)
- `ui/src/tests/` (new test, module registration)
- `docs/tasks/sortie-55.md`

## Must not touch

- `core`
- Schema/migrations
- Dependency manifests and lockfiles

## Dependencies

None.

## Safety checklist

- [ ] No new file operation: no plan, journal or undo change
- [ ] No filesystem or database I/O added on the UI thread
- [ ] Tests use temporary directories and the folder-backed fake trash
- [ ] No `unwrap()` / `expect()` outside tests, no `unsafe`, no comments

## Done when

- After a filter change the selected file is on screen in Grid and in List
- It is still on screen after switching between Grid and List following the filter change
- A `#[gpui::test]` with enough files to scroll covers the above by click or keystroke, and fails without the fix
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
