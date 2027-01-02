# Sortie

Desktop app for organizing, sorting and tagging files in a folder.
Stack: Rust + GPUI. Agent-assisted development; the maintainer is new to Rust.


## Pinned versions

- Rust toolchain: 1.100.0 (set in `rust-toolchain.toml`, edition 2024; matches the toolchain the pinned zed commit uses)
- GPUI: zed-industries/zed commit `a36d4850f3c087bfef8a3552e2e15d72d97efdf4` (2026-11-29), used as a git dependency with `rev = "a36d4850f3c087bfef8a3552e2e15d72d97efdf4"`. Never a floating branch or `*`.
- `Cargo.lock` is committed. Upgrading GPUI is its own change, never bundled with feature work.
- The crates.io `gpui` 0.2.x is outdated. Do not use it, and do not trust tutorials written against it.
- GPUI is pre-1.0 and its API changes often. For any GPUI API question, read the pinned GPUI source (checked out at `../vendor/zed`, crate in `../vendor/zed/crates/gpui`; keep that checkout at the pinned commit) instead of relying on memory.

## Architecture

Cargo workspace with a hard split between logic and UI:

- `core`: all product logic. **Must not depend on GPUI** or any UI crate.
  - folder scanning, file metadata
  - tag model and storage (SQLite via `rusqlite`; files are re-linked after external moves by a stable file ID or content hash)
  - sort/organize rules
  - operation journal (see Safety)
- `ui`: GPUI views, actions and keybindings. Thin: renders state and dispatches commands into core. No business logic here.
- `app` (optional): the binary that wires the two together.

If you are unsure where code belongs: if it can be tested without opening a window, it goes in `sortie-core`.

## Safety rules for file operations (non-negotiable)

This app moves and renames users' files. A bug here loses data.

1. Every mutating operation (move, rename, delete, retag) is described as a plan first and can be previewed (dry run) before it runs.
2. Every executed operation is recorded in the operation journal with enough information to undo it. Undo must be implemented before a new operation type ships.
3. Never permanently delete. Send to the OS trash, and make that undoable where the platform allows.
4. Never overwrite an existing file. Resolve name collisions explicitly (rename or ask), never silently.
5. Tests that touch the filesystem use temporary directories (`tempfile`), never real user paths or the repo itself.
6. No filesystem or database I/O on the UI thread. Run it on a background executor and send results back to the UI.
7. Handle symlinks, permission errors, files vanishing mid-scan, and non-UTF-8 paths deliberately. Use `Path`/`PathBuf`/`OsStr`, not `String`, for paths.

## Rust conventions

- No `unwrap()` / `expect()` in non-test code. Use `?`. Allowed only for a genuinely impossible state, and then use `expect("<why this cannot happen>")` so the message carries the reason instead of a comment.
- Errors: `thiserror` for typed errors in `sortie-core`, `anyhow` only at the binary boundary.
- No `unsafe` without discussing it first. The invariant goes in the discussion and the PR description, not in a comment.
- Prefer borrowing and plain owned structs. Do not reach for `Rc<RefCell<_>>`, `Arc<Mutex<_>>`, or sprinkled `.clone()` to get past the borrow checker. If the borrow checker is fighting you, stop and explain the design problem to the maintainer instead.
- Small modules, small functions, explicit types at public boundaries.

## Comments (banned)

- Never write comments, with no exceptions. This covers `//`, `/* */`, `///`, `//!`, `TODO`/`FIXME`/`SAFETY` notes, commented-out code, section dividers, and comments in tests, `Cargo.toml` and other config files you edit. If you feel one is needed, rename, retype or split the code instead.
- Do not add comments to code you touch, and do not strip existing comments from code you are not otherwise changing.
- Teaching-mode explanations and design rationale go in the chat reply or PR description, never in the code.
- `#[allow(...)]` and similar attributes are fine; give the reason in the PR description.
- Add dependencies sparingly: state why the dependency is needed and what was considered, before adding it.

## GPUI conventions

- Verify every GPUI API against the pinned source. If an API does not exist there, do not invent it or substitute an old one.
- Keep view state in GPUI entities, and keep domain state in `sortie-core` types that the entities hold. Notify/re-render only when state actually changes.
- Long-running or blocking work goes through GPUI's async/background executors, never inline in a render or event handler.
- Drive the UI through actions and keybindings rather than ad hoc handlers where possible.
- Every key lives in the tables of `core/src/shortcuts.rs` (`Shortcut` can be changed by the user, `FixedKey` cannot). A new shortcut needs a table line, its GPUI action and name in `ui/src/shortcuts.rs`, and a row in `ui/src/shortcut_help.rs`. Never call `KeyBinding::new` or write a key name in a view: use `key_text` and `key_label`.
- No UI component library: components are built on plain GPUI. Before hand-building one, look at how zed's own crates (e.g. `../vendor/zed/crates/ui`) build a similar component and follow that pattern. Do not depend on zed's `ui` crate without discussing it.

## UI style

The design system is the code: `ui/src/theme.rs` (colours) and `ui/src/controls.rs` (controls). There is no separate reference page.

- **Colours:** read them from `Palette`, never from a literal. Reuse a role before adding one; a new text role needs contrast tests in both modes.
  - Text: `text` for content, `text_muted` for labels, hints and secondary details, `text_hover` only for hovered text, `placeholder` only in empty inputs.
  - Surfaces: `root_bg` for the window and full screens, `well_bg` behind photos and in inputs, `dropdown_bg` for popups, `overlay_bg` for notes on top of a photo.
  - State: `selection` for selected or active, `cursor` for the current row in the list, `accent` for focus.
  - Meaning: `warning` when something needs attention, `error` for a failure, `decision_*`, `rating` and `label_*` only for those marks.
  - Never show a state by colour alone. Pair it with text, a symbol or a tooltip.
- **Controls:** use `button`, `primary_button`, `quiet_button` (secondary options such as settings and help), `segments` with `segment` (one choice out of a few), `popup`, `menu_row`, `key_hint` and `hint`. When the same styling is needed a second time, move it to `controls.rs`.
  - At most one `primary_button` per screen, for its main next step, and only while that step is available. Otherwise use `button`.
  - Pass the active or highlighted state to the control. Do not override its background.
  - Unavailable buttons stay visible at 0.4 opacity, and their handler does nothing.
  - Popups that cover clickable content call `.occlude()`.
- **Text size:** `text_sm` by default, `text_xs` for key hints, captions and tile names, `text_base` for the file name in the side panel, `text_lg` for screen titles, `text_xl` only for the welcome title. Large paging arrows use `ARROW_GLYPH_SIZE` from `controls.rs`.
- **Spacing:** use GPUI's scale. `gap_1` inside a group, `gap_2` between controls, `gap_3` or `gap_4` between groups, `p_3` around panels and screens. Use `px(...)` only for fixed sizes, and name the value as a constant.
- **Long text:** file names, paths and tags can be long. In a flex row, put them in a child with `.min_w_0()` that truncates or wraps.

## Definition of done

Before saying a task is finished, run and pass all of these, and report any that fail:

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Also: new core logic has unit tests, new file operations have undo tests, and the app builds with `cargo build`.

UI changes include `#[gpui::test]` tests (in `ui/src/tests/`) that drive new actions and flows by keystroke or action. Tests never use the real OS trash (install a folder-backed fake through the injected trash global).

## How to work

- Work in thin vertical slices, each one runnable. Suggested order: (1) window that lists a folder, (2) tag one file and persist it, (3) a sort rule with preview and undo, (4) bulk operations.
- Plan before large changes: say which crates and files will change and why, then implement.
- Do not refactor unrelated code or upgrade dependencies as a side effect of a feature.
- If requirements are ambiguous in a way that affects data safety or architecture, ask rather than guess.

## Teaching mode

The maintainer is learning Rust through this project. When you write non-trivial Rust, explain in your reply, never in code comments:

- Briefly explain ownership, borrowing, lifetime or trait choices that are not obvious, in plain language.
- When you pick `clone`, `Arc`, `Box`, or a lifetime annotation, say why it is needed.
- Prefer the simple, readable solution over the clever one, and mention the more advanced alternative only if it matters.

## Open decisions (update as they are made)

- Tag storage: SQLite in the app data directory, with a content hash for re-linking; written to files only on Process (decided 2026-11-29).
- Writing tags to files: XMP sidecars only for the MVP, never modify originals; embedded XMP/IPTC deferred (decided 2026-11-29).
- Rejected files: moved to a `_rejected` folder, not the OS trash (decided 2026-11-29).
- Cross-device moves: copy, verify, then send the original to the OS trash (decided 2026-11-29).
- UI component library: none (decided 2026-11-29). Plain GPUI.
- Design system: kept in code, with the rules under "UI style" (decided 2026-12-29).
- Settings: a key/value table in `sortie.db`; each save writes only the changed settings, so with two windows open the last change to a setting wins (decided 2027-01-02).
- Target platforms for v1: Windows, macOS and Linux (decided 2026-11-29).
- Implementation order: see `docs/implementation-plan.md`.
