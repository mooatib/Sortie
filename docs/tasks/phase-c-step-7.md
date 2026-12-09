# Task: phase-c-step-7

## Goal

Tags, ratings, colour labels and multi-selection (TAG-02, TAG-03, TAG-04, LST-03, INF-03,
Phase C step 7). The user can select one or several files (click, Ctrl/Cmd-click,
Shift-click, keyboard), give them 0-5 stars, a colour label and free-text tags (with
autocomplete from tags already used), and all of it persists in the session database and
is shown in the info panel and as badges in list and grid. Batch apply: an action on a
multi-selection applies to every selected file. No user file is touched (tags go to files
only on Process, Phase D).

## Design

- **Core, schema (this task owns the migration):** `db/schema.rs` adds migration V2:
  `files.rating INTEGER NOT NULL DEFAULT 0`, `files.label INTEGER NOT NULL DEFAULT 0`
  (0 = none), tables `tags(id, name TEXT NOT NULL UNIQUE COLLATE NOCASE)` and
  `file_tags(file_id REFERENCES files ON DELETE CASCADE, tag_id REFERENCES tags,
  PRIMARY KEY (file_id, tag_id))`. Existing V1 databases migrate losslessly (test it).
- **Row lifetime changes:** today a `files` row exists only for decided files and
  `Undecided` deletes it. A row must now exist while ANY of decision/rating/label/tags is
  non-default, and is deleted only when all are default. Orphan tags with no files may stay
  or be pruned; pick one and test it.
- **Core model:** new `crates/sortie-core/src/tags.rs` (or `annotation.rs`): `Rating`
  (0..=5, constructor validates), `Label` (enum: None, Red, Yellow, Green, Blue, Purple;
  `to_db`/`from_db` like `Decision`), tag-name normalisation (trim, collapse inner
  whitespace, reject empty and over-long names, case-insensitive identity, keep the first
  spelling), `TagSet` per file. `Row` gains `rating`, `label`, `tags`.
- **Session:** `Change` becomes a full per-file snapshot (decision, rating, label, tags)
  so the writer upserts one state. Add `set_rating`, `set_label`, `add_tag`, `remove_tag`,
  and batch variants taking `&[usize]` that queue one change per file that really changed
  (return how many changed). Add a pure `Selection` type (selected set + anchor + cursor)
  with `click`, `ctrl_click` (toggle), `shift_click` (range from anchor over the *visible*
  index list), `select_all`, `clear`, and correct behaviour when the visible list
  changes (filter/sort/rescan): indices are remapped or dropped, never left dangling. All
  unit tested without a window.
- **Autocomplete:** `Session::tag_suggestions(prefix, limit)` over tags known in the
  session and the DB (load all tag names for the open folder at scan time; prefix match
  case-insensitive, most-used first, then alphabetical). Pure function, tested.
- **DB:** `writer.rs` writes the snapshot (tags: upsert names, replace the file's links
  in the same transaction). `load.rs` loads rating/label/tags for matching and re-linked
  rows (re-linking after external moves must carry them along: test).
- **UI** (`sortie-ui`):
  - `file_list.rs`: replace the single selection with core `Selection`; mouse click,
    Ctrl/Cmd and Shift click in list and grid; Shift+Up/Down extend; Ctrl/Cmd+A selects
    all. The viewer and info panel follow the cursor (the focused file). Rating, label
    and tag badges next to the decision badge in list rows and grid tiles.
  - Actions and keybindings (`actions.rs`, `lib.rs`): `SetRating0..5` on keys `0`-`5`,
    colour labels on `6`-`9` plus a clear key (Lightroom style; check no conflict with
    existing bindings), apply to the whole selection. Keep/Reject/Undecided also apply to
    the whole selection now.
  - `right_panel.rs`: with several files selected show "N files selected" plus the common
    rating/label/tags (mixed shown as "mixed"); tag chips with remove buttons; a tag
    text input at the bottom with an autocomplete dropdown. Enter adds the typed tag (or
    the highlighted suggestion) to all selected files; Backspace on empty input does not
    delete tags. The input is hand-built in a new `tag_input.rs`, following
    `../vendor/zed/crates/gpui/examples/input.rs` (verify every API against the pinned
    source). While it has focus, the digit/keep/reject key actions must not fire (use a
    key context).
  - `workspace.rs`: wires actions to the session, schedules the existing background save
    (no DB I/O on the UI thread; reuse the current save path).
- Rating/label filters are Step 8, not here.

## May touch

- `crates/sortie-core/src/db/schema.rs`, `db/writer.rs`, `db/load.rs`, `db/store.rs`
  (only as needed), `db/mod.rs`
- `crates/sortie-core/src/session.rs`, `decision.rs` (only if needed), `lib.rs` (`pub mod`
  / re-exports), new `crates/sortie-core/src/tags.rs`, `selection.rs`
- `crates/sortie-ui/src/file_list.rs`, `workspace.rs`, `actions.rs`, `lib.rs`,
  `right_panel.rs`, `thumbnail_grid.rs` (badges and selection only), new `tag_input.rs`
- `crates/sortie-app/src/main.rs` only if a signature must change
- `docs/tasks/phase-c-step-7.md`, `docs/implementation-plan.md` (mark status, if tracked)

## Must not touch

- `Cargo.toml` / `Cargo.lock` (no new crates)
- Journal/undo core (does not exist yet), `preview/**`, `thumbnail/**` except the UI file
  above, `scan.rs`, `metadata.rs`
- Any existing V1 migration text (add V2, never edit V1)

## Dependencies

none.

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (n/a: edits session DB state only, no file operation; writing tags to files is Phase D)
- [x] Journaled and undoable (n/a: no file operation; tag edits are reversible by the user in the UI)
- [x] No overwrite, no permanent delete (user files never touched)
- [ ] No I/O on the UI thread
- [ ] Filesystem tests use `tempfile`, never real user paths
- [ ] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (`Path`/`OsStr`)
- [ ] No `unwrap()`/`expect()` in non-test code
- [ ] V1 to V2 migration is lossless and transactional (tested on a V1 database with decisions)

## Tests

- migration V1 to V2 keeps decisions; V2 is idempotent
- rating/label validation and db round-trip; tag normalisation (case, whitespace, empty, long, unicode)
- session: single and batch set/add/remove produce exactly the expected pending changes; no-op changes queue nothing
- writer/load: round-trip of rating, label, tags; row deleted only when all default; re-link after move keeps them; failed write loses nothing (`restore_pending`)
- selection: click, ctrl, shift ranges (forward/backward), extend, select all, anchor kept, remap after filter/sort change
- autocomplete: prefix, case-insensitive, ordering, limit, empty prefix

## Done when

- New core logic has unit tests
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
