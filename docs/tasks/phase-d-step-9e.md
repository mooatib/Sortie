# Task: phase-d-step-9e

## Goal

Write tags as XMP sidecars (TAG-06, sidecar-only MVP). When Process runs, each kept file that has
a rating, a colour label or tags gets an `<base name>.xmp` sidecar next to its final location.
Sidecar writes are part of the previewed plan, journaled, and undone with the run. Originals are
never opened for writing. An existing sidecar is merged, never overwritten blindly: the previous
version is backed up in the app data directory first and undo restores it.

## Decisions (taken with the maintainer)

- Dependency: add `quick-xml` to `sortie-core` (pure Rust) for reading and rewriting XMP.
- Naming: `IMG_0001.xmp` (base name + `.xmp`, Lightroom convention; `Path::with_extension("xmp")`).
  When two kept files share a base name in the same folder (JPEG + RAW) only the first gets the
  sidecar; the other is listed as skipped (`SkipReason::SidecarShared`). Never write one sidecar twice.
- Not verified against Lightroom/digiKam/darktable (spike 1b open item): say so in the PR.

## Design

Core `crates/sortie-core/src/xmp/` (new module, `pub mod xmp` in `lib.rs`):
- `XmpMetadata { rating: Rating, label: Label, keywords: Vec<String> }` and
  `render_sidecar(existing: Option<&[u8]>, meta: &XmpMetadata) -> Result<Vec<u8>, XmpError>` (thiserror).
- No existing content: emit a standard `<x:xmpmeta>` / `rdf:RDF` / `rdf:Description` document
  (xpacket wrapper included) with `xmp:Rating`, `xmp:Label` and `dc:subject` as `rdf:Bag`.
- Existing content: stream-rewrite with quick-xml. Every property we do not manage is preserved
  untouched. Merge rules: Rating is written only when > 0, Label only when not None, keywords are
  the union (existing first, case-insensitive dedupe). Existing Rating/Label may be attributes of
  `rdf:Description` or child elements, and `rdf:Description` may be an empty element; handle all.
  Remove our managed properties from every Description and emit the merged ones in the first.
  Ensure the `xmp` and `dc` namespaces are declared. Malformed XML -> `XmpError`, which makes the
  planned sidecar a skip, never a write. Escaping of `& < > "` and non-ASCII must round-trip.
- `sidecar_path(media: &Path) -> PathBuf`.

Plan (`crates/sortie-core/src/plan/`):
- `PlanItem` gains `rating: Rating` and `label: Label` (filled in `from_row`).
- `OutputSettings.write_sidecars: bool`, default true.
- `OperationPlan.sidecars: Vec<PlannedSidecar>`; `PlannedSidecar { media: PathBuf (final media path),
  path: PathBuf, content: Vec<u8>, base: SidecarBase }` with
  `SidecarBase::{New, FromSource(PathBuf), Merge { previous_hash: QuickHash }}`.
- For each kept item with something to write, final media path = the op destination, or the item
  path when skipped as `AlreadyAtDestination`; other skips get no sidecar. Base content: sidecar at
  the destination if it exists (Merge, record the hash of what was read), else the sidecar next to
  the source if it exists (FromSource, content merged, source sidecar untouched), else New.
  Plan-time read failures or malformed XML -> a `Skipped` entry for the media file with a new
  `SkipReason::SidecarUnreadable(String)`.
- `sidecar_count()` / `sidecar_merge_count()` helpers for the preview.

Journal (`crates/sortie-core/src/journal/`):
- `JournalKind::Sidecar => "sidecar"`; `begin_run` inserts sidecar ops after file ops (destination =
  sidecar path, source = None initially). No schema change (kind is free text; source/size/hash exist).
- `execute(plan, conn, trash, backups: &Path, cancel, progress)`: after the media op of a sidecar
  reached Done (track done destinations; for AlreadyAtDestination items no op is needed), write it:
  - New / FromSource: write to a temp file in the same folder (`create_new`), fsync, then
    `move_file`-style no-replace publish. Fail if the target exists.
  - Merge: re-hash the current file; if it differs from `previous_hash` fail the op ("changed since
    planned"). Copy it into `backups` under a unique name (verify the copy by hash), record the
    backup path in the op's `source`, then write temp + atomic `fs::rename` over the sidecar.
  - mark_done with size and blake3 hash of the written content. Media op failed/skipped -> sidecar
    op marked skipped ("its file was not processed").
- `undo_run` for Sidecar ops (reverse order): current file hash must equal the journal hash else
  problem "modified since written". New: trash the sidecar. Merge (source = backup): trash the
  current sidecar, then `move_file` the backup back to the sidecar path. Already gone -> fine.
- `recover_interrupted` for a Started Sidecar op: if the file's hash equals nothing known, mark it
  failed with "interrupted: the sidecar was left as is"; never delete anything.
- Callers: `crates/sortie-ui/src/process_panel.rs` passes `backups` = parent of the db path joined
  with `sidecar-backups` (create it on the background thread before execute); add a toggle
  "Write tags as XMP sidecars" (on by default) that replans; the preview shows the sidecar count
  (and how many merge into an existing sidecar) and `sources_moved` logic is unchanged.
- Update `docs/implementation-plan.md` 9e (naming decided, quick-xml) and `docs/open-issues.md`
  (existing sidecars next to moved sources are not moved along; embedded XMP untouched).

Tests (tempfile; undo tests mandatory): xmp render new, merge with attribute-form and element-form
existing sidecars, foreign properties preserved, empty Description, escaping/non-ASCII, malformed
input; plan: sidecar planned for copy/move/in-place/already-at-destination, collision-suffixed
destination name, shared base name, base choice (New/FromSource/Merge), toggle off, rejects get
none, non-UTF-8 name (unix); journal: execute writes, undo trashes created, undo restores backup,
undo refuses when modified, merge refused when changed since plan, media failure skips sidecar,
no overwrite of a file that appeared, recovery marks Started op failed and deletes nothing.

## May touch

- `crates/sortie-core/src/xmp/**` (new), `crates/sortie-core/src/lib.rs`, `crates/sortie-core/src/plan/**`,
  `crates/sortie-core/src/journal/**`, `crates/sortie-core/Cargo.toml`, `Cargo.lock`
- `crates/sortie-ui/src/process_panel.rs`, `crates/sortie-ui/src/workspace.rs`
- `docs/implementation-plan.md`, `docs/open-issues.md`, `docs/tasks/phase-d-step-9e.md`

## Must not touch

- `db/**` (no schema change), `session.rs`, GPUI pin, other Cargo.toml files, unrelated refactors

Overlap check: `git worktree list` shows only the source checkout (main) and this worktree; no
other open task spec.

## Dependencies

- `quick-xml` (sortie-core): reads and rewrites XMP while preserving unknown properties. Considered:
  `xmp_toolkit` (C++ SDK, heavy build on three platforms) and a hand-written parser (error-prone).
  Pick the newest compatible version already in the cargo registry cache if offline.

## Safety checklist (see CLAUDE.md)

- [ ] Mutating ops are planned and previewable
- [ ] Journaled and undoable (undo tests included)
- [ ] No overwrite, no permanent delete
- [ ] No I/O on the UI thread
- [ ] Filesystem tests use `tempfile`, never real user paths
- [ ] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (`Path`/`OsStr`)
- [ ] No `unwrap()`/`expect()` in non-test code
- [ ] No comments anywhere in code or config

## Done when

- New core logic has unit tests; new file operations have undo tests
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
