# Task: sortie-7-thumb-inflight-cap

## Goal

The thumbnail job cap holds across session switches: stale jobs from a previous session keep counting until they finish. The cache no longer keeps a separate key set that can drift from LRU evictions.

## May touch

- `ui/src/file_list.rs`, `ui/src/job_counter.rs`, `ui/src/lib.rs`
- `core/src/preview/cache.rs`
- `docs/open-issues.md`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (no file operations)
- [x] Journaled and undoable (no file operations)
- [x] No overwrite, no permanent delete
- [x] No I/O on the UI thread
- [x] Filesystem tests use `tempfile`, never real user paths (no filesystem tests)
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (unchanged)
- [x] No `unwrap()`/`expect()` in non-test code

## Done when

- Unit tests for the job counter and `PreviewCache::drain`
- fmt, clippy, test, build all pass
