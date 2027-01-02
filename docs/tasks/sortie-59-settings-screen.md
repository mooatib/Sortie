# Task: sortie-59-settings-screen — Settings screen with theme choice: Light, Dark or Device

## Goal

A Settings screen, opened from the top bar or by `Ctrl-,` / `Cmd-,` and closed with Escape, where the theme can be set to Light, Dark or Device. Theme is its first setting; SORTIE-60 and later items add to it.

## Decisions

- Stacked on `feat/sortie-58-settings` (PR #79), which adds the saved settings. Merge that PR first.
- Device is the default. With Device, the theme follows system changes while the app runs. With Light or Dark, system changes have no effect.
- `Ctrl-T` / `Cmd-T` stays, as proposed in the ticket and already built in SORTIE-58: it switches to the opposite of the theme on screen and saves that as Light or Dark. It also works on the Settings screen.
- The saved theme is read in the background before the window opens, so the other theme never flashes. The wait is capped: if the database is slow or unreadable, the window opens with the system theme and the normal load applies the saved theme later.
- On the Settings screen, Left / Right change the focused setting. The theme setting has focus when the screen opens.

## May touch

- `core/src/settings.rs` and its export in `core/src/lib.rs` (list of theme choices, stepping between choices)
- `ui/src/settings_screen.rs` (new), `ui/src/workspace.rs`, `ui/src/theme.rs`, `ui/src/top_bar.rs`, `ui/src/controls.rs`, `ui/src/actions.rs`, `ui/src/lib.rs`, `ui/src/i18n.rs`, `ui/src/shortcut_help.rs`
- `ui/src/tests/` (new `settings_screen.rs`, `settings.rs`, `mod.rs`)
- `app/src/main.rs`
- `README.md`

## Must not touch

- Schema/migrations, `core/src/db/`
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core, Process screen, file list

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (no file operations here)
- [x] Journaled and undoable (no file operations here)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (`Path`/`OsStr`)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- Choosing a theme applies it at once and it is kept after a restart
- With Light or Dark chosen, a system theme change has no effect
- With Device chosen, a system theme change updates the app without a restart
- Choosing Device applies the current system theme at once
- A saved Light or Dark theme is applied before the first frame
- The screen is fully usable by keyboard, in English and French, and uses the shared controls
- Browsing and decision shortcuts do nothing while the screen is open, and focus returns to the window when it closes
- The shortcut help and README are updated
- UI tests cover the three choices, system changes, the shortcut and the startup theme
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
