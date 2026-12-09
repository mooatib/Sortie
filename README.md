# Sortie

Sortie is a desktop app for sorting a messy folder of hundreds or thousands of files (photos first)
in one sitting: review each file at full size, keep or reject it with one key, tag it, then
organize everything in a single previewed, undoable batch.

- **Keyboard-first**: one decision per file in under a second.
- **Non-destructive**: nothing on disk changes until you press Process, and every change is previewed first.
- **Local and offline**: your files never leave your computer.
- **Cross-platform**: Windows, macOS and Linux. Open source, GPL-3.0.

> **Status: early development (v0.1, pre-release).** Sortie is being built in thin vertical
> slices; the Process step (the only one that moves or renames files) is not implemented yet,
> so the app currently never modifies your files.

## What works today

- Pick a folder (`Ctrl-O`, `Cmd-O` on macOS) and list its files, with totals and sorting by name, date, size or type.
- Large viewer for JPEG and PNG, plus embedded previews of DNG and Fuji RAF files. Fit, zoom and pan.
- Keep / Reject / Undecided per file, with counters. Decisions are stored in a local SQLite database and survive restarts.
- Info panel with file metadata (EXIF and basic file information).

Planned next: thumbnail grid, tags, ratings and colour labels, filters, then Process
(copy/move/organize with preview and undo, XMP sidecar tags). See the
[implementation plan](docs/implementation-plan.md) and the
[product definition](docs/Sortie%20—%20Product%20Definition%20%26%20Functional%20Scope.md).

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| `Ctrl-O` / `Cmd-O` | Open folder |
| `←` `↑` / `→` `↓` | Previous / next file |
| `P` / `X` / `U` | Keep / Reject / Undecided |
| `=` / `-` | Zoom in / out |
| `0` / `Z` | Fit to panel / zoom to 100% |

## Safety principles

Sortie moves and renames your files, so these rules are non-negotiable (details in [CLAUDE.md](CLAUDE.md)):

1. Every change is planned and can be previewed (dry run) before it runs.
2. Every executed operation is journaled and undoable. No new operation type ships without undo.
3. Files are never permanently deleted, and never overwritten. Rejected files go to a `_rejected` folder.
4. Tags are written to XMP sidecar files, never into your original files.
5. No file or database I/O on the UI thread.

## Build and run

Requirements: [rustup](https://rustup.rs) (it installs the pinned toolchain, Rust 1.100.0, from
`rust-toolchain.toml` automatically) and a GPUI checkout next to this repo.

GPUI is pinned to a specific [zed](https://github.com/zed-industries/zed) commit
(`a36d4850f3c0`). The `../vendor/zed` checkout (at that commit) is used as the reference
source for the GPUI API.

```sh
cargo run            # build and start the app
cargo build --release
```

**Linux** also needs system packages (Debian/Ubuntu names):

```sh
sudo apt-get install -y libasound2-dev libfontconfig-dev libglib2.0-dev libssl-dev \
  libvulkan1 libwayland-dev libx11-xcb-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libzstd-dev libva-dev
```

The session database lives in the per-user app data directory (`Sortie/sortie.db`).

## Development

Before opening a pull request, these must pass (also run in CI on Linux, macOS and Windows):

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build
```

Layout (Cargo workspace with a hard split between logic and UI):

| Crate | Role |
| --- | --- |
| `crates/sortie-core` | All product logic: scanning, metadata, previews, session database, decisions, sorting. No GPUI dependency; testable without a window. |
| `crates/sortie-ui` | GPUI views, actions and keybindings. Thin: renders state and dispatches into core. |
| `crates/sortie-app` | The binary that wires the two together. |

Other docs: [CONTRIBUTING.md](CONTRIBUTING.md) (PR checks), [CLAUDE.md](CLAUDE.md)
(architecture, safety and Rust conventions), [docs/open-issues.md](docs/open-issues.md),
[docs/spikes/](docs/spikes/) (research notes, e.g. XMP). Parallel task workflow:
`scripts/wt.sh` and `docs/tasks/`.

## License

[GPL-3.0](LICENSE)
