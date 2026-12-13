# Task: phase-e-step-10-theme

## Goal

Light and dark themes (Step 10, "light and dark themes"). The UI renders from a single theme
palette instead of hard-coded colour literals. Dark uses exactly today's colours, so the current
look is unchanged. Light is a new palette with the same structure and readable contrast. The
theme follows the OS appearance at startup and can be flipped in the app with one shortcut.

## Decisions (taken while scoping)

- Presentation only: the theme lives in `sortie-ui`. Nothing in `sortie-core` changes.
- Mechanism: `crates/sortie-ui/src/theme.rs` with `enum Mode { Light, Dark }` and a `Palette`
  struct of named colour fields (for example `panel_bg`, `border`, `text_muted`, `selection`,
  `cursor`, `accent`, `warning`, `error`, `hover`). `Palette::for_mode(Mode) -> Palette` is a pure
  function and is unit tested. The active palette is a GPUI global, read in render via
  `cx.global::<Theme>()` (verify `set_global`, `global`, `Global` in `../vendor/zed/crates/gpui`
  before use).
- Dark palette values are the literals currently in the code, copied one-to-one. Any literal that
  is used for two different roles keeps two fields, so the dark look does not change.
- Startup mode: follow the OS appearance. Read `WindowAppearance` from the pinned GPUI source
  (`platform.rs`). Dark or unknown maps to Dark; Light maps to Light.
- Switching: one action `ToggleTheme` with a key binding that is not used in `lib.rs` (check
  before choosing; proposed `mod-t`). The toggle only swaps the global and notifies.
- No persistence of the chosen theme in this task (it resets on restart). State this in the PR.
- Colours set by user data (decision colour badges, label dots in `file_list.rs` and
  `right_panel.rs`) keep their RGB values in both modes unless they are unreadable on light; if a
  badge colour fails contrast on light, the palette may hold a separate value for it. State which.
- No theme for the viewer's image background beyond a palette field; the image itself is not
  recoloured.

## May touch

- `crates/sortie-ui/src/theme.rs` (new: `Mode`, `Palette`, `Theme` global, `for_mode`, tests)
- `crates/sortie-ui/src/lib.rs` (`mod theme;`, bind the toggle key, set the global at startup via
  a function called from `bind_keys` or a new `init` fn; `pub use` if needed)
- `crates/sortie-ui/src/actions.rs` (add `ToggleTheme`)
- `crates/sortie-ui/src/workspace.rs` (global read, toggle action handler, root colours)
- `crates/sortie-ui/src/left_panel.rs`, `right_panel.rs`, `file_list.rs`, `process_panel.rs`,
  `viewer.rs`, `tag_input.rs`, `shortcut_help.rs` (replace hard-coded `rgb(...)`/`rgba(...)`/`hsla(...)`
  with palette lookups; no behaviour change)
- `docs/tasks/phase-e-step-10-theme.md`

## Must not touch

- `crates/sortie-core/**` and any file-operation, journal, plan, undo, db or xmp code
- `Cargo.toml` / `Cargo.lock`, GPUI pin, `rust-toolchain.toml`, `crates/sortie-ui/Cargo.toml`
- Existing key bindings and their behaviour
- Any user-visible text (the language task owns strings)
- `docs/implementation-plan.md` (maintainer updates it after merge)
- Comments of any kind (CLAUDE.md bans them)

## Overlap check (step 3): resolved

The language task (PR #24, English and French UI) is merged to `main`. It touched the same view
files this task changes for palette lookups. This branch was rebased on `origin/main` after that
merge, so the conflict is gone and there is no open overlap.

## Dependencies

None. No new crates.

## Safety checklist (see CLAUDE.md)

- [x] Not applicable: no file operations, no database or filesystem I/O.
- [x] No I/O on the UI thread (OS appearance is read from GPUI state, not from disk).
- [x] No `unwrap()`/`expect()` in non-test code.
- [x] No comments anywhere in code or config.

## Done when

- With the OS in dark mode, the window renders identically to `origin/main` (checked by reading
  the palette against the old literals; a screenshot is optional and stated in the PR if not run).
- `ToggleTheme` switches between the two palettes at runtime and re-renders.
- Unit tests: `Palette::for_mode(Dark)` equals the old literals for each field; `Light` and `Dark`
  differ; the Light text colours have a contrast ratio of at least 4.5:1 against the Light panel
  background (test computes the ratio).
- No `rgb(0x`/`rgba(`/`hsla(` literal remains in the listed view files except in `theme.rs`.
  Check by grep and list any remaining hits in the PR.
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
