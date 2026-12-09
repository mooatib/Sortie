# Task: phase-b-step-6

## Goal

Thumbnail grid (LST-01 thumbnails, LST-02, Phase B step 6): the file list can be switched
between the detailed list and a virtualized thumbnail grid. Thumbnails are generated on a
background executor and cached on disk in the app data directory. Each tile shows a
decision badge. Read-only with respect to user files; the only writes are to the app's own
thumbnail cache directory.

## Design

- New `crates/sortie-core/src/thumbnail/` (no change to `preview/`, which step 5 owns):
  - `generate.rs`: `generate(path, max_side) -> Result<Thumbnail, ThumbnailError>`; decodes
    JPEG/PNG with the `image` crate under the same size/alloc limits as `preview::decode`,
    applies EXIF orientation, resizes to fit `max_side` (default 256) keeping aspect ratio.
    `Thumbnail` is plain owned RGBA, no GUI types. Other extensions (incl. RAW until step 5
    lands) give `ThumbnailError::Unsupported`; the UI shows a placeholder tile.
  - `disk_cache.rs`: `ThumbnailDiskCache::new(dir)`; key = blake3 of (path bytes via
    `path_codec`/OsStr bytes, size, modified time, max_side). Entries stored as JPEG/PNG
    files `<hex>.png` in `dir`. `get(entry)` returns the thumbnail or `None` on miss or
    corrupt file (a corrupt entry is treated as a miss, never an error). `put` writes to a
    temp name then renames, so a crash never leaves a half file. Never touches user files;
    only paths under `dir`. A changed size/mtime gives a new key (stale entries are simply
    unused; a `prune(max_bytes)` removes oldest-modified files over a budget).
  - `ThumbnailError` (thiserror) in `thumbnail/mod.rs`.
  - `thumbnail::load(entry, cache) -> Result<Thumbnail, _>`: cache hit else generate+put.
    Cache write failure is ignored (thumbnail still returned).
  - Grid math in core, testable without a window: `grid_layout(width, tile, gap) ->
    columns` and `row_range_for(...)` helpers.
- UI (`sortie-ui`): a `Grid` view mode in `file_list.rs` (toggle action + keybinding +
  small button in the header), rendered with a `uniform_list` of rows of tiles (fixed tile
  size, virtualized). Visible tiles request thumbnails via `cx.background_spawn`; results
  go into an in-memory LRU (reuse `PreviewCache`) as `Arc<RenderImage>`; bounded number of
  in-flight jobs; requests dropped for tiles scrolled away is nice-to-have. Selection,
  sort, filter, keyboard navigation (left/right/up/down in grid) keep working and the
  viewer follows the selection. Tile badges: decision (Keep/Reject/Undecided colour).
  Rating and tag badges are NOT in this step (no ratings/tags exist yet; Phase C step 7
  adds them), noted in the PR.
- `sortie-app/main.rs`: pass a thumbnail cache dir `dirs::cache_dir()/Sortie/thumbnails`
  (fall back to `data_dir`) into `SortieWindow::new`, only the minimal signature change.
- **Measure** (plan requirement): a `#[ignore]`d benchmark-style test or small example that
  generates thumbnails for 5,000 synthetic JPEGs in a tempdir and prints time to first
  results and total (cold and warm cache). Report numbers in the PR; state honestly if the
  < 3 s target for first thumbnails is not met.

## May touch

- `crates/sortie-core/src/thumbnail/` (new), `crates/sortie-core/src/lib.rs` (one `pub mod` line)
- `crates/sortie-ui/src/file_list.rs`, `workspace.rs`, `actions.rs`, `lib.rs`, new
  `crates/sortie-ui/src/thumbnail_grid.rs`
- `crates/sortie-app/src/main.rs` (cache dir wiring only)
- `docs/tasks/phase-b-step-6.md`, `docs/implementation-plan.md` (mark step status, if tracked)

## Must not touch

- Schema/migrations, `Cargo.toml` / `Cargo.lock` (no new crates needed: image, blake3, dirs exist)
- Journal/undo core, sort, session, db, scan
- `crates/sortie-core/src/preview/**`, `error.rs`, `viewer.rs` (step 5 is open and owns them)

## Dependencies

none.

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (n/a: no user-file mutation)
- [x] Journaled and undoable (n/a)
- [x] No overwrite, no permanent delete (user files never written; cache writes are temp+rename in the cache dir only)
- [ ] No I/O on the UI thread (generation and cache reads/writes on background executor)
- [ ] Filesystem tests use `tempfile`, never real user paths
- [ ] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (`Path`/`OsStr`)
- [ ] No `unwrap()`/`expect()` in non-test code

## Tests

- generate: fits max_side keeping aspect; orientation applied; small image not upscaled;
  unsupported ext; corrupt file -> error; missing file -> Io.
- disk cache: miss then hit round-trip; changed mtime/size is a miss; corrupt entry is a miss;
  prune keeps under budget; no temp files left after put; cache dir missing is created.
- grid math: columns for various widths, row ranges.
- ignored 5,000-file measurement test.

## Done when

- New core logic has unit tests
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
