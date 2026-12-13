# Task: phase-e-step-10

## Goal

Keyboard shortcut help overlay (SES-02, Must). Pressing `?` in the main window opens an overlay
listing every keyboard shortcut the window and its panels use, grouped by purpose. `Escape` or `?`
closes it. Scope is the overlay only: the rest of Step 10 (drag-and-drop source folder SRC-01,
EN/FR UI and light/dark themes, packaging and release builds) is deliberately left for later tasks.

## Decisions (taken while scoping)

- "polish" in Step 10 covers four separate items. This task takes the first, smallest, UI-only
  slice (SES-02). It changes no file operation and no core logic.
- The shortcut list is presentation data kept next to the overlay in `sortie-ui`. It is a static
  table of `(keys, description)` rows, not derived from GPUI keymaps at runtime, so the overlay
  cannot drift from what the reader sees in the spec review. Rows must match `lib.rs` bindings.
- Overlay open/closed state lives on `SortieWindow` (a `bool`); notify only when it changes.
- Not in scope: a settings screen, customising bindings, localisation of the help text (Step 10
  EN/FR item).

## May touch

- `crates/sortie-ui/src/actions.rs` (add `ToggleShortcutHelp`, `CloseShortcutHelp`)
- `crates/sortie-ui/src/lib.rs` (bind `?` and `escape` for the overlay; `mod shortcut_help;`)
- `crates/sortie-ui/src/shortcut_help.rs` (new: the overlay view and its static rows)
- `crates/sortie-ui/src/workspace.rs` (state field, action handlers, overlay rendered over the window)
- `docs/tasks/phase-e-step-10.md`

## Must not touch

- `crates/sortie-core/**` (no logic change), any file-operation, journal, plan or db code
- `Cargo.toml` / `Cargo.lock`, GPUI pin, `rust-toolchain.toml`
- Existing bindings and their behaviour; the process panel's `escape` binding stays as is
- Comments of any kind (CLAUDE.md bans them)
- `docs/implementation-plan.md` (updated by the maintainer after merge, not here)

Overlap check: `git worktree list` shows the source checkout (main) and this worktree only; no
other open task spec in `docs/tasks/` touches `sortie-ui`.

## Dependencies

None. No new crates.

## Safety checklist (see CLAUDE.md)

- [x] Not applicable: no file operations, no database or filesystem I/O.
- [x] No I/O on the UI thread (none added).
- [x] No `unwrap()`/`expect()` in non-test code.
- [x] No comments anywhere in code or config.

## Done when

- `?` opens the overlay in the main window; `?` or `Escape` closes it; other keys behave as before
  while it is open except that the overlay does not swallow selection keys silently (decide and
  state in the PR: simplest is that the overlay only closes and does not forward keys)
- Every row in the overlay matches a binding in `lib.rs` (checked by reading the file, listed in the PR)
- Unit test: the static rows table is non-empty, has no empty keys or descriptions, and contains
  no duplicate keys (pure data test in `shortcut_help.rs`)
- Pinned GPUI API used for the overlay is verified in `../vendor/zed/crates/gpui`, not from memory
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
- Manual check is not required for the PR; state in the PR that the overlay was not visually
  verified unless it was run
