# Task: sortie-12-jpeg-scaled-decode

## Goal

Cold thumbnail generation of large JPEGs decodes at reduced size using a DCT-scaled decode (1/2, 1/4, 1/8), instead of decoding at full resolution. Output behavior (orientation, size limits, errors, non-JPEG handling) stays unchanged; anything the scaled path cannot handle falls back to the existing `image` path.

## May touch

- `core/src/thumbnail/generate.rs`
- `core/Cargo.toml`, `Cargo.lock` (add `jpeg-decoder`)
- `docs/open-issues.md` (mark the issue resolved)

## Must not touch

- Schema/migrations
- Journal/undo core
- `ui/`, `app/`, other thumbnail modules

## Dependencies

`jpeg-decoder` 0.3: pure Rust, no unsafe-free requirement on our side. The `image` crate's `zune-jpeg` backend has no DCT scaling, so reduced-size decode is not reachable through `image`. Alternatives: `turbojpeg` (C library, build burden on three platforms), `zune-jpeg` directly (no scaling), downscale after full decode (the current slow path).

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (n/a, read-only)
- [x] Journaled and undoable (n/a)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread (unchanged, runs in the existing background generation)
- [x] Filesystem tests use `tempfile`
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (`Path`)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- Unit tests for scaled decode (dimensions, orientation, fallback on corrupt/CMYK)
- fmt, clippy, test, build all pass
