# Task: sortie-60-shortcuts — Let users change keyboard shortcuts

## Goal

Every shortcut can be changed from a Shortcuts section in Settings. Key bindings, the shortcut help and every key hint on screen read from one table, so they always show the key that works.

## Decisions

- Stacked on `feat/sortie-59-settings-screen` (PR #80), itself stacked on PR #79. Merge those first.
- One PR, with the action table as its own first commit and no behaviour change in that commit.
- The table, key parsing, conflict rules and saved changes live in `core/src/shortcuts.rs`, without GPUI. The UI maps each table action to its GPUI action and contexts, and converts between GPUI keystrokes and the core key type.
- Each action has a stable stored name, a default key, and the set of places where it is active: main window, tag box, empty tag box, folder menu, Process, shortcut help, Settings. Two actions conflict only when they share a key and at least one place. Places must match today's GPUI contexts.
- Keys use `secondary` for Ctrl or Cmd, so one default and one saved value work on every platform. Physical Ctrl on macOS stays distinct from Cmd.
- One action can cover an open and close pair: the help key also closes the help, and the folder menu key also closes the menu.
- Undo in the main window and Undo in Process are separate actions that may share a key.
- Fixed keys: Escape everywhere, the text editing keys in the tag box, arrows and Enter inside the folder menu, and the navigation keys of the Settings screen. They take part in conflict checks and can never be replaced.
- A key that types text is never active in the tag box, including the empty tag box, whatever action it is given to. Option combinations on macOS and Ctrl+Alt (AltGr) on Windows and Linux count as typing text. Such a key still works in the other places of that action.
- On a conflict nothing changes until the user chooses: Replace, which leaves the other action without a key, or Cancel. A fixed key offers only Cancel. Resetting one action to a default key that is now in use asks in the same way.
- An action can have no key. It is then saved as such, shown as "None" in Settings, left out of key hints, and can be given a key again.
- Only differences from the defaults are saved, one row per action in the existing `settings` table (`shortcut.<name>`). Choosing the default again, or resetting, deletes the row.
- Saved values are checked when loaded. An unknown action or unreadable key is ignored and the default is used. If a saved key meets another action's default, the saved key wins and the other action has no key. If two saved keys collide, the first in table order keeps it and the other falls back to its default if free, otherwise to no key. The result never depends on row order.
- The `?` button in the top bar is removed, because Settings lists the same keys. The help and its `?` key stay, and a "View all shortcuts" button in Settings opens the help whatever its key is.
- Settings stays reachable from its top bar button, which does not depend on any shortcut.

## May touch

- `core/src/shortcuts.rs` (new), `core/src/settings.rs`, `core/src/db/settings.rs`, `core/src/lib.rs`
- `ui/src/shortcuts.rs` (new), `ui/src/shortcut_settings.rs` (new), `ui/src/lib.rs`, `ui/src/actions.rs`, `ui/src/settings_screen.rs`, `ui/src/workspace.rs`, `ui/src/controls.rs`, `ui/src/i18n.rs`
- `ui/src/shortcut_help.rs`, `ui/src/decision_bar.rs`, `ui/src/top_bar.rs`, `ui/src/folder_menu.rs` (key hints)
- `ui/src/tag_input.rs`, `ui/src/process_panel.rs` (contexts and key hints only)
- `ui/src/tests/`
- `app/src/main.rs` (only if startup needs it)
- `README.md`, `CLAUDE.md` (shortcut rule only)

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core, plan, file list
- The rest of SORTIE-53 (French wording, compact help, tag box leftovers)

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (no file operations here)
- [x] Journaled and undoable (no file operations here)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (no paths here)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- A changed shortcut works at once, the old key stops working, and the change is kept after a restart
- The help overlay and every key hint show the current key, with Ctrl or Cmd according to the platform
- A key already used in the same place is never reassigned silently: the user sees which action has it and chooses
- The same key in separate places stays allowed
- An invalid saved shortcut falls back to its default and the other settings still load
- Settings can be opened whatever the shortcuts are
- Keys that type text never fire an action while typing a tag, including in an empty tag box
- While a new key is being recorded, no action runs and Escape cancels
- The Shortcuts section is fully usable by keyboard and by mouse, in English and French, and scrolls to the focused row
- Every action in the table appears in Settings and in the help, and has a name in both languages
- Tests cover changing, conflict (Replace and Cancel), fixed keys, reset one, reset all, no key, invalid saved values and restart
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
