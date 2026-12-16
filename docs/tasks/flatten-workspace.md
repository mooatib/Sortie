# Task: flatten-workspace

## Goal

Move the three workspace members from `crates/` to the repo root as `core/`, `ui/` and `app/`, so the layout is flat with short folder names. Package names (`sortie-core`, `sortie-ui`, `sortie-app`), the binary name, Rust `use` paths and `Cargo.lock` entries stay the same. This is a layout-only change: no code edits and no dependency changes.

## May touch

- `crates/sortie-core/`, `crates/sortie-ui/`, `crates/sortie-app/` (moved with `git mv` to `core/`, `ui/`, `app/`)
- `Cargo.toml` (root): `members` and nothing else
- `ui/Cargo.toml`: `sortie-core` path only
- `app/Cargo.toml`: `sortie-ui` path only
- `CLAUDE.md`: the `crates/` paths in the Architecture section and the `ui_tests` path in the testing section
- `README.md`: layout table
- `docs/implementation-plan.md`: the Cargo workspace line
- `docs/open-issues.md`: "Found in `crates/...`" paths
- `docs/tasks/_template.md`: the `crates/...` placeholder
- `docs/tasks/flatten-workspace.md` (this spec)

## Must not touch

- `docs/tasks/phase-*.md` and `docs/tasks/ui-test-harness.md`: finished specs, kept as historical records
- Any Rust source code (`*.rs`), dependency versions, features, or `[patch]` sections
- `Cargo.lock`: expected to stay byte-identical, since path dependencies are not recorded there by location
- Schema/migrations, journal/undo core

## Dependencies

None. No crates are added, removed or upgraded.

## Safety checklist (see CLAUDE.md)

- [x] Mutating ops are planned and previewable (not applicable: no file operations in the app change)
- [x] Journaled and undoable (not applicable)
- [x] No overwrite, no permanent delete (not applicable)
- [x] No I/O on the UI thread (not applicable)
- [x] Filesystem tests use `tempfile`, never real user paths (no new tests)
- [x] Symlinks, permission errors, vanishing files and non-UTF-8 paths handled (not applicable)
- [x] No `unwrap()`/`expect()` in non-test code (no code changed)

## Done when

- `crates/` no longer exists; `core/`, `ui/`, `app/` hold the three crates, moved with `git mv` so `git status` shows renames
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build`
- `git diff --stat Cargo.lock` is empty
- `grep -rln "crates/sortie" --exclude-dir=target --exclude-dir=.git . | grep -v "docs/tasks/phase-"` prints nothing except `docs/tasks/ui-test-harness.md`, which is a finished spec kept as a historical record
