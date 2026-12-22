# Task: sortie-30-magic-numbers

## Goal

Replace unexplained magic numbers (TIFF/IFD layout offsets and test bytes, civil-date arithmetic) with named constants. No behavior change; format.rs reuses `CivilDate::from_days_since_epoch` instead of a duplicate algorithm.

## May touch

- `core/src/preview/raw.rs`, `core/src/preview/decode.rs`
- `core/src/format.rs`, `core/src/plan/date.rs`
- `docs/open-issues.md`

## Must not touch

- Schema/migrations
- `Cargo.toml` / `Cargo.lock`
- Journal/undo core

## Dependencies

none

## Safety checklist (see CLAUDE.md)

- [x] No file operations changed
- [x] No `unwrap()`/`expect()` added in non-test code

## Done when

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
