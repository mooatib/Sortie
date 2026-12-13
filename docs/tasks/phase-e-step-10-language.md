# Task: phase-e-step-10-language

## Goal

English and French UI (Step 10, "English and French UI"). Every user-visible string in
`sortie-ui` is shown in the language chosen at startup: French when the OS locale
(`LC_ALL`, then `LC_MESSAGES`, then `LANG`) starts with `fr`, English otherwise. Both
languages are complete: no key is missing in either.

## Decisions (taken while scoping)

- Mechanism: a hand-written table in `crates/sortie-ui/src/i18n.rs`. A `Language` enum (`En`,
  `Fr`) and a `Text` enum with one variant per message, plus `Text::get(self, Language) -> &'static str`.
  No localisation crate (Fluent, gettext) is added: the message count is small and a plain match
  is easier to review and to check for completeness at compile time.
- Language detection is a pure function `Language::from_locale(&str) -> Language` (unit tested),
  plus a thin `Language::from_env()` that reads the three env vars. Detection happens once at
  startup.
- The chosen language is stored as a GPUI global (`cx.set_global`) set when the app starts, so
  views read it without threading a parameter through every constructor. Confirm the global API
  in `../vendor/zed/crates/gpui` before using it (for example `set_global`, `global`, `Global`
  trait). If a global is awkward for a given view, pass `Language` as a field instead and say so.
- No in-app language switcher and no persistence in this task. State in the PR that switching
  requires restart.
- Core error messages (`sortie-core/src/error.rs` `Display` text) stay English in this task.
  Any UI message that wraps them is translated; the wrapped core text is not.
- Dates, sizes and numbers keep their current formatting (`format.rs`); no French date format here.
- Keyboard key names (`Ctrl/Cmd + O`, `Escape`, `Enter`, etc.) are not translated. Only
  descriptions are.
- `FileKind::label()` and similar core labels are not changed. The UI maps them to translated
  text where they are shown, or leaves the mapping for a follow-up if it cannot be done without
  touching core (state which in the PR).
- Tests: `Text` variants are exhaustively matched by the compiler; add a unit test that every
  `Text` has a non-empty English and French string, and that the two differ for every variant
  except ones that are the same word in both languages (list those explicitly in the test, no
  comments allowed).

## May touch

- `crates/sortie-ui/src/i18n.rs` (new: `Language`, `Text`, `get`, `from_locale`, `from_env`, tests)
- `crates/sortie-ui/src/lib.rs` (`mod i18n;`, `pub use` if needed)
- `crates/sortie-app/src/main.rs` (set the language global at startup, one call only)
- `crates/sortie-ui/src/workspace.rs`, `left_panel.rs`, `right_panel.rs`, `file_list.rs`,
  `process_panel.rs`, `viewer.rs`, `tag_input.rs`, `shortcut_help.rs` (replace literal strings
  with `Text` lookups; no behaviour change)
- `docs/tasks/phase-e-step-10-language.md`

## Must not touch

- `crates/sortie-core/**` (no logic change, no label or error change)
- Any file-operation, journal, plan, undo, db or xmp code
- `Cargo.toml` / `Cargo.lock`, GPUI pin, `rust-toolchain.toml`, `crates/sortie-ui/Cargo.toml`
- Key bindings in `lib.rs` and their behaviour; keys in the shortcut help table stay as they are
- `docs/implementation-plan.md` (maintainer updates it after merge)
- Comments of any kind (CLAUDE.md bans them)

Overlap check: `git worktree list` shows the source checkout (main) and this worktree only; no
other open task spec touches `sortie-ui` or `sortie-app`.

## Dependencies

None. No new crates.

## Safety checklist (see CLAUDE.md)

- [x] Not applicable: no file operations, no database or filesystem I/O (env read only, at startup).
- [x] No I/O on the UI thread (none added).
- [x] No `unwrap()`/`expect()` in non-test code.
- [x] No comments anywhere in code or config.

## Done when

- Launching with `LANG=fr_FR.UTF-8` shows French; with `LANG=en_US.UTF-8` or unset, English.
  (Not required to be run; state in the PR whether it was run.)
- Unit tests for `from_locale` (`fr_FR.UTF-8`, `fr`, `en_US`, empty, `C`, `POSIX`) and for the
  completeness of `Text`.
- No English literal left in the listed view files that is user-visible, except the explicit
  exceptions in this spec (key names, core error text). Check by grepping for `"[A-Z]` in those files
  and listing the remaining hits in the PR.
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
