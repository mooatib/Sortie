# Task: phase-d-step-9b

## Goal

Operation journal and Copy, with undo (PRC-02 copy, PRC-04, PRC-05; Phase D step 9b). The
Process panel gets a Run button for the Copy strategy: the plan from 9a is executed on a
background thread with progress, cancel and a per-file error report. Every operation is written
to a write-ahead journal before it runs and marked done after. "Undo last run" sends the copies
to the OS trash. Move and Organize in place stay preview-only (9c).

## Design

- **Schema V3** (this task owns it), in the existing session database, migration appended to
  `db/schema.rs` with a migration test from V2:
  - `runs(id, kind, created_ns, state)`; state: running, finished, cancelled, undone, partly_undone.
  - `journal_ops(id, run_id, seq, kind, source BLOB, destination BLOB, state, size, hash BLOB,
    error TEXT)`; kind: copy, mkdir; state: planned, started, done, failed, skipped, undone,
    undo_failed. Paths use the existing `path_codec` (non-UTF-8 safe).
- **Core, new `crates/sortie-core/src/journal/`** (small modules):
  - `mod.rs`: `Journal` over a `&Connection`: `begin_run(&OperationPlan)` writes the run and all
    ops as `planned` in one transaction; `mark_started`, `mark_done(size, hash)`, `mark_failed`,
    `finish_run`; `last_undoable_run`; `ops_of(run)`. Typed `JournalError` (thiserror).
  - `copy.rs`: copies one file without ever overwriting: open the destination with
    `create_new`, stream the bytes, flush and sync, then verify size and blake3 hash against the
    source. On any error remove only the partial file this call created. A destination that
    already exists is a per-file error, never replaced. Source vanished / permission denied are
    per-file errors.
  - `run.rs`: `execute(plan, &Connection, &CancelFlag, progress: &mut dyn FnMut(Progress))`.
    Order: record run, create `dirs_to_create` (journaled as mkdir, parents first), then each
    copy: `mark_started` before touching disk, `mark_done` after. Continues past per-file errors
    and returns a `RunReport { run_id, done, failed: Vec<(PathBuf, error)>, cancelled }`. Cancel is checked between files;
    files already copied stay and the run is recorded as cancelled (and is undoable). A plan
    containing a `Move` op is refused with a typed error (9c).
  - `recover.rs`: `recover_interrupted(&Connection, &dyn Trash)`: for ops left `started` after a
    crash: destination missing -> failed; destination present and matching the source's size and
    hash -> done; otherwise it is a partial file this run created -> trash it, failed.
  - `undo.rs` + `trash.rs`: trait `Trash { fn trash(&self, path: &Path) -> Result<(), TrashError> }`;
    `OsTrash` implements it with the `trash` crate; tests use a fake that moves the file into a
    tempdir. `undo_run(run_id, &Connection, &dyn Trash) -> UndoReport`: for each `done` copy in
    reverse order, trash the destination **only if** it still exists and its size and hash match
    the journal (otherwise leave it and report "modified since copy" / "already gone"); then
    remove created directories that are empty (`remove_dir`, never recursive). Marks ops undone /
    undo_failed and the run undone / partly_undone. Never touches sources.
- **UI** (thin; all I/O on the background executor, rule 6): `process_panel.rs` gets Run (enabled
  only for Copy with a non-empty plan, with a short note for Move/Organize), a progress line
  (n of m, current file), Cancel, the per-file error list after the run, and "Undo last run" with
  its result report. Opens its own `Connection` on the background thread, like other DB users.
  Actions with key bindings only if a clean fit; keep `workspace.rs`/`lib.rs`/`actions.rs` diffs
  minimal. Run recovery once at startup on the background executor.
- Journal and undo tests use `tempfile` and the fake trash: copy happy path, existing destination
  never overwritten, cancel mid-run then undo, crash recovery (simulated started op, with partial
  and complete destination), undo refuses a modified copy, undo removes only empty created dirs,
  vanished source, non-UTF-8 names (unix), unreadable source (unix), Move op refused, migration V2->V3.

## May touch

- new `crates/sortie-core/src/journal/**`; `crates/sortie-core/src/db/schema.rs` (V3) and
  `db/mod.rs` (version assertion); `crates/sortie-core/src/lib.rs` (module + re-exports);
  `crates/sortie-core/Cargo.toml`, workspace `Cargo.toml`, `Cargo.lock` (the `trash` dependency only)
- `crates/sortie-ui/src/process_panel.rs`; small additions to `workspace.rs`, `lib.rs`, `actions.rs`
- `docs/tasks/phase-d-step-9b.md`

## Must not touch

- `plan/**` (9a, finished), `session.rs`, `file_list.rs`, `left_panel.rs`, `filter.rs`
- Existing tables' columns (V3 only adds tables)
- GPUI pin

Overlap check: no other open task worktree or PR (9a is merged; its worktree is stale).

## Dependencies

- `trash` crate (OS trash on Windows/macOS/Linux; needed because CLAUDE.md rule 3 requires the
  OS trash and hand-rolling three platform implementations is unsafe). Considered: `opener`/shell
  out (not portable), own freedesktop implementation (error-prone). State the exact version and
  its transitive additions in the PR. Hidden behind our `Trash` trait so tests never touch the
  real trash. Everything else (blake3, rusqlite) already exists.

## Safety checklist (see CLAUDE.md)

- [ ] Mutating ops are planned and previewable (9a plan is what runs; preview stays)
- [ ] Journaled and undoable (undo tests included)
- [ ] No overwrite, no permanent delete (`create_new`; undo uses trash only)
- [ ] No I/O on the UI thread
- [ ] Filesystem tests use `tempfile`, never real user paths or the real trash
- [ ] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (`Path`/`OsStr`)
- [ ] No `unwrap()`/`expect()` in non-test code
- [ ] No comments anywhere (CLAUDE.md)

## Done when

- New core logic has unit tests; new file operations have undo tests
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
