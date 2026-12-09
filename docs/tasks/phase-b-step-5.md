# Task: phase-b-step-5

## Goal

RAW preview (VWR-04, Phase B step 5): selecting a DNG or Fuji RAF file in the viewer shows
its embedded JPEG preview, through the same decode/cache/neighbour path as JPEG and PNG.
Read-only: no file is modified.

## Design

- New `crates/sortie-core/src/preview/raw.rs`, hand-written container parsing, no new crate:
  - **RAF**: magic `FUJIFILMCCD-RAW `; JPEG offset (u32 big-endian) at byte 84, length at 88.
  - **DNG** (TIFF, either byte order): walk IFD0, IFD1 and `SubIFDs` (tag 330) with a depth
    limit and a visited-offset set (no loops). Collect JPEG candidates from
    `JPEGInterchangeFormat/Length` (513/514) and from `StripOffsets/StripByteCounts`
    (273/279) where `Compression` (259) = 7 or 6.
  - Candidates are tried largest first; each must start with the JPEG SOI bytes and decode
    (the full-resolution lossless-JPEG raster of a DNG fails to decode and is skipped).
  - Every offset/length is bounds-checked against the file length; nothing panics on
    truncated or hostile files. Read only the needed byte range, not the whole RAW.
  - Orientation: if the embedded JPEG carries no EXIF orientation, apply IFD0 Orientation
    (tag 274) of the DNG.
- `decode.rs`: refactor so the JPEG/PNG decode from bytes is shared; `decode()` dispatches
  by extension: `jpg/jpeg/png` as today, `dng/raf` to `raw`. `is_supported` includes
  `dng`, `raf`. Other RAW formats stay `Unsupported` ("No preview").
- New `PreviewError::NoEmbeddedPreview { path }` for a valid-looking RAW with no usable JPEG;
  malformed container reuses `Decode`/`Io` where it fits, otherwise a new variant.
- UI: expected to need no change (`is_image` calls `is_supported`). Touch only if the
  "No preview" text or a test needs adjusting.

## May touch

- `crates/sortie-core/src/preview/raw.rs` (new), `preview/decode.rs`, `preview/mod.rs`
- `crates/sortie-core/src/error.rs` (new `PreviewError` variants only)
- `crates/sortie-ui/src/viewer.rs` (only if strictly needed)
- `docs/tasks/phase-b-step-5.md`, `docs/implementation-plan.md` (mark step done, if it tracks status)

## Must not touch

- Schema/migrations, `Cargo.toml` / `Cargo.lock`
- Journal/undo core, sort, session, db, scan

## Dependencies

none (the container formats needed are tiny; a RAW crate would pull in far more than a
JPEG-offset lookup).

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (n/a: read-only)
- [x] Journaled and undoable (n/a: no mutation)
- [x] No overwrite, no permanent delete (n/a)
- [x] No I/O on the UI thread (decode already runs on the background executor)
- [x] Filesystem tests use `tempfile`, never real user paths
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (`Path`/`OsStr`)
- [x] No `unwrap()`/`expect()` in non-test code

## Tests (synthetic fixtures built in tests, in tempdirs)

- RAF with embedded JPEG: correct size; RAF with offset/length beyond EOF: error.
- DNG little- and big-endian, JPEG via 513/514 and via strips; preview in a SubIFD;
  largest-first with an undecodable candidate skipped; IFD loop terminates;
  no JPEG: `NoEmbeddedPreview`; orientation from IFD0 applied.
- Every truncation of a synthetic DNG and RAF fails or succeeds without panicking.
- Extension case-insensitive; `is_supported` covers dng/raf.

## Done when

- New core logic has unit tests
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
