# Task: readme

## Goal

Add a comprehensive but concise `README.md` at the repo root: what Sortie is, current status,
features, build/run prerequisites, repo layout, development checks, and links to the docs.
Docs only; no code changes.

## May touch

- `README.md` (new)

## Must not touch

- Any Rust source, `Cargo.toml` / `Cargo.lock`, schema/migrations, journal/undo core
- `CLAUDE.md`, `CONTRIBUTING.md`, `docs/` other than this spec

## Dependencies

None.

## Safety checklist (see CLAUDE.md)

- [x] Not applicable: no file operations, no code. README must state the safety principles accurately.

## Done when

- README facts (versions, commands, layout, status) match the repo at `origin/main`
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo build` still pass (unchanged code)
