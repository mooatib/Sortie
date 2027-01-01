# Task: sortie-58-settings — Save application settings between launches

## Goal

Sortie keeps its settings between launches. This task adds the typed model, the storage and the load/save path, and proves them with one setting: the theme chosen with `Ctrl-T` / `Cmd-T`. SORTIE-59, SORTIE-60 and SORTIE-61 add the Settings screen and the other settings on top.

## Decisions

- Storage: a `settings` table (one text key and value per row) in `sortie.db`, migration V5. No new dependency.
- Saving writes only the settings that changed. With two Sortie windows open, the last change to a setting wins, and other settings are left alone. An open window does not pick up the other one's changes until its next launch.
- A save that fails is reported and not retried, so an old value can never overwrite a newer choice made in another window. The next change saves as usual.
- Unknown keys and invalid values are ignored on load and left in the database.
- The theme defaults to Device. `Ctrl-T` saves Light or Dark, as proposed in SORTIE-59. Until SORTIE-59 adds its screen, nothing in the app switches back to Device.

## May touch

- `core/src/settings.rs`, `core/src/db/settings.rs` (new), `core/src/db/schema.rs`, `core/src/db/mod.rs`, `core/src/lib.rs`
- `ui/src/workspace.rs`, `ui/src/theme.rs`, `ui/src/i18n.rs`, `ui/src/top_bar.rs` (notices only)
- `ui/src/tests/settings.rs` (new) and its `mod` line
- `README.md`, `CLAUDE.md` (open decisions)

## Must not touch

- Existing migrations V1 to V4
- Journal/undo core, Process screen, file list
- `Cargo.toml` / `Cargo.lock`

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (no file operations here)
- [x] Journaled and undoable (no file operations here)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (no paths stored)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- A changed setting is still there after a restart
- A missing, unknown or invalid value falls back to its default and the other settings still load
- A V4 database migrates with its decisions, tags and journal entries intact
- A failed save shows a notice and the app keeps working
- Two windows on one database are tested
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
