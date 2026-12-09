# Task: phase-d-step-9a

## Goal

Plan and preview (OUT-01..03, PRC-01; Phase D step 9a). Core turns the session's kept files,
an output strategy (Copy / Move / Organize in place, default Copy), a target folder and a
folder pattern (`{year}/{month}-{day} {tag}`) into an `OperationPlan`. The plan reads the
filesystem but never writes it. Name collisions get a suffix inside the plan. A preview screen
lists every planned operation. **Nothing is executed in this step**: no copy, move, journal or
undo (those are 9b/9c), so there is no Run button.

## Design

- **Core, new `crates/sortie-core/src/plan/`** (small modules, registered in `lib.rs`):
  - `date.rs`: `CivilDate { year, month, day }`; `from_exif(&str)` (`YYYY:MM:DD HH:MM:SS`);
    `from_system_time(SystemTime)` in UTC, via a days-from-civil algorithm (no new crate).
    Invalid values give `None`.
  - `pattern.rs`: `FolderPattern::parse(&str) -> Result<_, PatternError>`. Tokens `{year}`,
    `{month}` (2 digits), `{day}` (2 digits), `{tag}`. `/` separates folders. Unknown token,
    unclosed brace, absolute pattern, `..` segment: typed error. `render(&PatternInput)`
    returns a relative `PathBuf`. Rendered values are sanitised per segment (no path
    separators, no `<>:"\|?*` or control chars, no trailing dot/space, never `.`/`..`, empty
    segments dropped). `{tag}` = first tag in `TagSet` order, `untagged` if none; unknown date
    renders `unknown`.
  - `mod.rs`: `Strategy { Copy, Move, OrganizeInPlace }` (default Copy), `OutputSettings
    { strategy, target: Option<PathBuf>, pattern }`, `PlanItem` (entry path, date, tags),
    `OpKind { Copy, Move }`, `PlannedOp { kind, source, destination, collision_suffixed }`,
    `Skipped { source, reason }` with reasons (already at destination, source vanished,
    destination parent is a file, no target chosen...), `OperationPlan { operations, skipped,
    dirs_to_create }` with summary counts. Organize in place uses the source root as base and
    plans `Move`; Copy/Move use `target`. Missing target for Copy/Move is a typed error.
  - Helper to build `PlanItem`s from `&[Row]` (Keep decisions, or a given index list). Reads
    `Row` only; **does not modify `session.rs`**. Rejected files are out of scope (9d).
  - Collisions: a destination is taken if it exists on disk (`symlink_metadata`, so broken
    symlinks count) or an earlier op in the same plan claimed it (compare case-insensitively
    so the plan is also safe on case-insensitive filesystems). Then add ` (2)`, ` (3)`... to
    the stem, keep the extension, build names with `OsString` so non-UTF-8 names survive.
    Never plan an overwrite. Deterministic: items are processed in input order.
  - Dates come from the caller (`PlanItem.date`), so planning does no EXIF reading itself.
- **UI** (thin; plan building and previews on the background executor, rule 6):
  - New `crates/sortie-ui/src/process_panel.rs`: a "Process" preview view. Controls for
    strategy (Copy/Move/Organize in place), target folder (native folder picker, like Open
    Folder), and the folder pattern (reuse the existing text input if cleanly reusable,
    otherwise preset patterns plus a note; say which in the PR). Lists every operation
    (source -> destination, collision badge), skipped items with reasons, counts. Date per
    file: EXIF capture time read in the background, fallback to the file's mtime.
  - An action `ShowProcess` (+ key binding and a way to close the panel with Escape). Wire in
    `workspace.rs`/`lib.rs`/`actions.rs` with the smallest possible diff, because step 8
    also edits those files.
  - Settings are not persisted in this step (no schema change).

## May touch

- new `crates/sortie-core/src/plan/**`, `crates/sortie-core/src/lib.rs` (module + re-exports only)
- new `crates/sortie-ui/src/process_panel.rs`; small additions to `crates/sortie-ui/src/workspace.rs`,
  `lib.rs`, `actions.rs`
- `docs/tasks/phase-d-step-9a.md`

## Must not touch

- Schema/migrations, `db/**`, `Cargo.toml` / `Cargo.lock`
- `session.rs` (step 8 edits it), `file_list.rs`, `left_panel.rs`, `filter.rs`
- Journal/undo core (does not exist yet; 9b owns it)

Overlap note: open worktree `Sortie-phase-c-step-8` edits `session.rs`, `lib.rs` (core),
`file_list.rs`, `workspace.rs`, `left_panel.rs`, `lib.rs` (ui). Shared files are limited to
additive lines in `lib.rs` and `workspace.rs`; expect a trivial merge at most.

## Dependencies

none (UTC civil-date maths is written by hand; no `chrono`/`time`).

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (this step is the plan; it executes nothing)
- [x] Journaled and undoable: not applicable yet, nothing runs; 9b adds journal + undo
- [x] No overwrite, no permanent delete (collision tests: on-disk, in-plan, case-insensitive)
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (`Path`/`OsStr`)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- Heavy unit tests in core: pattern parse/render/sanitise, date parsing and UTC conversion
  (leap years, epoch, pre-1970), collisions, organize-in-place, already-in-place skip, vanished
  source, non-UTF-8 names (unix only), parent-is-a-file, determinism
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
