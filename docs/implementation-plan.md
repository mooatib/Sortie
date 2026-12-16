# Sortie — Implementation Plan

Nov 29, 2026. Derived from `Sortie — Product Definition & Functional Scope.md` and `CLAUDE.md`.

Each step is a thin vertical slice: it ends with a runnable app and passes
`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`
and `cargo test --workspace`. Requirement IDs refer to the product definition.

## Decisions taken for this plan

| Topic | Decision |
| --- | --- |
| Tech stack | Rust + GPUI (resolves the product doc's open question) |
| Platforms | Windows, macOS and Linux from the first release |
| Undo | PRC-05 is promoted to Must: no operation type ships without undo (CLAUDE.md safety rule 2) |
| Tag storage | SQLite app database while working; written to files only on Process |
| Writing tags to files (TAG-06) | MVP writes **XMP sidecar files only**, for every format. Embedded XMP/IPTC is deferred. This deviates from TAG-06 on purpose: sidecars never modify the user's original file and are trivial to undo |
| Rejected files (PRC-03) | Moved to a `_rejected` folder, not the OS trash. Fully undoable on all three platforms (OS trash restore is not available on macOS through the `trash` crate) |
| Cross-device moves | `rename` first; if source and target are on different filesystems: copy, verify (size + hash), then send the original to the OS trash. Undo restores from the copy |
| Database location | App data directory (per-OS standard location). Sortie never adds its own files to the user's folder, apart from the outputs the user asks for (`_rejected`, sidecars, organized folders) |
| "Sort by" vs "sort rules" | SRT-01 only orders the list. The "sort/organize rules" in CLAUDE.md are the output folder and rename patterns (OUT-03/04) |

## Phase A — Foundation

### Step 0. Scaffold
- Cargo workspace: `crates/sortie-core`, `crates/sortie-ui`, `crates/sortie-app`.
- GPUI as a git dependency pinned by `rev`; `Cargo.lock` committed.
- GPL-3.0 `LICENSE`, `CONTRIBUTING.md` stub.
- CI matrix on Windows, macOS, Linux: fmt, clippy, test, build.
- **Done when:** the app opens an empty window with the three-column layout (left panel, viewer, right panel).

### Step 1. List a folder — SRC-01 (picker), SRC-02, INF-01, LST-01 (list view), SRT-01, LST-04 (total)
- Core `scan` module: walks the folder on a background executor and returns `FileEntry` values (`PathBuf`, size, dates, file type). Errors are collected per entry (permission denied, file vanished, unreadable), never abort the scan.
- Symlinks are not followed by default. Non-UTF-8 paths handled via `OsStr`.
- Sort by name, modified date, size, type.
- UI: virtualized list (GPUI `data_table.rs` / `list_example.rs` patterns) so 50k entries stay smooth.
- **Done when:** picking a folder lists its files, with a total count, and sorting works.

### Step 1b. Spike: XMP sidecar read/write (throwaway)
- Confirm how to read existing XMP (embedded packet in JPEG/DNG and existing sidecars) and write a sidecar that Lightroom, digiKam and darktable read.
- Settle the sidecar naming convention (`IMG_0001.xmp` vs `IMG_0001.RAF.xmp`) — matters when a JPEG and a RAW share a base name.
- Output: a dependency recommendation (or a decision to write the XML ourselves), discussed before adding anything.

### Step 2. Session database and Keep/Reject — TAG-01, TAG-05, SES-01, FLT-03, LST-04
- `rusqlite`, database in the app data directory.
- File identity: path + size + modified time, plus a content hash used to re-link after external moves.
- Writes run on a background executor, batched to land within 1 s.
- Keep / Reject / Undecided as GPUI actions with keybindings; counters for kept, rejected, undecided.
- **Done when:** decisions survive closing and reopening the app.

## Phase B — Seeing the files

### Step 3. Viewer for JPEG and PNG — VWR-01, VWR-02, VWR-03
- Decode off the UI thread; cache neighbouring images for instant previous/next (< 100 ms target).
- Fit to panel, zoom to 100%, pan. Reference: GPUI `image_gallery.rs`, `image_loading.rs`.

### Step 4. Metadata reading — INF-02, FLT-02 (capture date), SRC-03
- EXIF (camera, lens, exposure, ISO, GPS, capture date), plus existing XMP/IPTC tags, ratings and labels (using the step 1b findings).
- New dependency justified before adding.

### Step 5. RAW preview — VWR-04
- Extract the embedded JPEG from DNG and Fuji RAF.

### Step 6. Thumbnail grid — LST-01 (thumbnails), LST-02
- Background thumbnail generation with an on-disk cache in the app data directory.
- Decision, rating and tag badges on each item.
- **Measure** against the target: 5,000 files, first thumbnails in < 3 s.

## Phase C — Tagging and filtering

### Step 7. Tags, ratings, labels, multi-selection — TAG-02, TAG-03, TAG-04, LST-03, INF-03
- Free-text tags with autocomplete (hand-built text input following GPUI `input.rs`).
- 0–5 stars and colour label; single, Ctrl/Cmd and Shift selection; batch apply.

### Step 8. Filters — FLT-01 to FLT-04
- Pure filter logic in core with unit tests; filters combine with AND.

## Phase D — Process (the only phase that touches files on disk)

### Step 9a. Plan and preview — OUT-01 to OUT-03, PRC-01
- Core turns (session, output strategy, folder pattern) into an `OperationPlan`. No I/O beyond reading.
- Folder pattern tokens, e.g. `{year}/{month}-{day} {tag}`.
- Name collisions resolved in the plan with a suffix, never an overwrite.
- Preview screen lists every planned operation.
- Heaviest test coverage of the project lives here.

### Step 9b. Operation journal and Copy, with undo — PRC-02 (copy), PRC-04, PRC-05
- Copy first: it is the safest operation.
- Write-ahead journal: each operation is recorded before it runs and marked done after, so a crash mid-run is recoverable.
- Progress, cancel, per-file error report.
- Undo: send the copies to the OS trash.
- Undo tests with `tempfile` directories.

### Step 9c. Move and Organize in place, with undo
- Same-filesystem `rename`; cross-filesystem copy + verify + trash original (see decisions).
- Undo moves files back; refuses (and reports) if the original location is now occupied.

### Step 9d. Rejected files — PRC-03
- Move rejected files into `_rejected` (decided: directly inside the source folder, flat, whatever the output strategy; a toggle in the Process panel turns it off). Undo moves them back.

### Step 9e. Write tags as XMP sidecars — TAG-06 (sidecar-only MVP)
- Sidecar creation is a planned, previewed, journaled operation.
- An existing sidecar is never overwritten: it is merged, and the previous version is backed up in the app data directory so undo can restore it.
- Undo: remove created sidecars (to trash) or restore the backed-up previous version.
- Decided: the sidecar is named `<base name>.xmp` (Lightroom convention, `IMG_0001.xmp`); when two kept files share a base name in one folder only the first gets a sidecar and the other is listed as skipped. `quick-xml` reads and rewrites the XMP so properties Sortie does not manage are preserved. Not yet verified against Lightroom, digiKam or darktable (spike 1b open item).

## Phase E — Polish

### Step 10.
- Keyboard shortcut help overlay (SES-02): done (#23).
- English and French UI: done (#24). Light and dark themes: done (#25).
- Drag-and-drop source folder (SRC-01) and release packaging: moved to Phase F (steps 12 and 14).

## Phase F — MVP gaps

### Step 11. File type and date filters — FLT-01, FLT-02
- Filter by type (JPEG, RAW, PNG, video, PDF, other) and by date (EXIF capture date, else modified date), combined with AND.
- Pure logic in core with unit tests; UI in the left panel.

### Step 12. Drag-and-drop source folder — SRC-01
- Drop a folder on the window to set it as the source, as the folder picker does.
- Check the GPUI drop API against the pinned source first.

### Step 13. Validation on real files and at scale
- Real DNG and RAF files from several cameras; Process run, cancel and undo in a window.
- Measure viewer timing and the 5,000- and 50,000-file targets; record results in `docs/open-issues.md`.

### Step 14. Release packaging for Windows, macOS and Linux
- Tag-triggered CI job that attaches runnable builds for all three platforms to a GitHub release.
- Unsigned first; signing is a separate decision.

## Later (Should / Could, after the MVP)

Embedded XMP/IPTC writing, rename patterns (OUT-04), recent folders (SRC-04), number-key tags (TAG-07), external metadata change detection (TAG-08), camera/lens/size filters (FLT-05/06), sort by rating/decision (SRT-02), video and PDF preview (VWR-05), CSV log (PRC-06), filter presets, duplicate detection, compare view, device detection.
