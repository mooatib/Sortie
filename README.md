# Sortie

Sortie is a desktop app for sorting a messy folder of hundreds or thousands of files (photos first)
in one sitting: review each file at full size, keep or reject it with one key, tag it, then
organize everything in a single previewed, undoable batch.

- **Keyboard-first**: one decision per file in under a second.
- **Non-destructive**: nothing on disk changes until you press Process, and every change is previewed first.
- **Local and offline**: your files never leave your computer.
- **Cross-platform**: Windows, macOS and Linux. Open source, GPL-3.0.

> **Status: early development (v0.1, pre-release).** Sortie is being built in thin vertical
> slices. The Process step now moves, copies and renames files, always after a preview and with
> undo. Packaging and release builds are not available yet: build from source.

## What works today

- Pick a folder (`Ctrl-O`, `Cmd-O` on macOS) and list its files, with totals and sorting by name, date, size or type. Switch between list and thumbnail grid (`G`).
- Large viewer for JPEG and PNG, plus embedded previews of DNG and Fuji RAF files. Fit, zoom and pan.
- Keep / Reject / Undecided per file, star ratings (0 to 5), colour labels and free-form tags, on one file or a multi-selection.
- Filters by decision, rating, label and tag.
- Info panel with file metadata (EXIF and basic file information).
- Process (`Ctrl-E`, `Cmd-E` on macOS): preview the plan, then Copy, Move or Organize in place into folders. Rejected files go to a `_rejected` folder. Tags, ratings and labels are written as XMP sidecars. Every run is journaled and can be undone.
- Keyboard shortcut help overlay (`?`, or View all shortcuts in Settings), English and French UI (chosen from the system locale).
- Settings screen (`Ctrl-,`, `Cmd-,` on macOS): set the theme to System (follows your desktop), Light or Dark. The choice is remembered.
- Every keyboard shortcut can be changed in Settings. If the new key is already in use, Sortie says by what and asks before replacing it.
- Decisions, ratings, labels and tags are stored in a local SQLite database and survive restarts.

Planned next: drag-and-drop of a source folder, then packaging and release builds for
Windows, macOS and Linux. See the [implementation plan](docs/implementation-plan.md) and the
[product definition](docs/Sortie%20—%20Product%20Definition%20%26%20Functional%20Scope.md).

## Keyboard shortcuts

Press `?` in the app for the full list with your current keys. To change a shortcut, open Settings from the
top bar, pick a row with `↑` `↓`, press `Enter`, then press the new key. `Backspace` resets the row. `Esc`, the
text editing keys of the tag box and the arrows in menus are fixed. The main defaults:

| Key | Action |
| --- | --- |
| `Ctrl-O` / `Cmd-O` | Open folder |
| `←` `↑` `→` `↓` | Previous / next file (with `Shift`: extend selection) |
| `Ctrl-A` / `Cmd-A` | Select all |
| `P` / `X` / `U` | Keep / Reject / Undecided |
| `0`–`5` | Star rating |
| `6` `7` `8` `9` / `Ctrl-9` | Label red / yellow / green / blue / purple (`L` clears) |
| `T` | Edit tags |
| `G` | Toggle thumbnail grid |
| `=` / `-` | Zoom in / out |
| `F` / `Z` | Fit to panel / zoom to 100% |
| `Ctrl-E` / `Cmd-E` | Open Process |
| `Ctrl-,` / `Cmd-,` | Open Settings |
| `?` | Shortcut help |

## Safety principles

Sortie moves and renames your files, so these rules are non-negotiable (details in [CLAUDE.md](CLAUDE.md)):

1. Nothing on disk changes until you press Process, and every change is planned and previewed (dry run) first.
2. Every executed operation is journaled and undoable. No new operation type ships without undo.
3. Files are never permanently deleted, and never overwritten. Rejected files go to a `_rejected` folder; cross-device moves copy, verify, then send the original to the OS trash.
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

The session database, which also holds the settings, lives in the per-user app data directory (`Sortie/sortie.db`), next to the thumbnail cache and sidecar backups.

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
| `core` | All product logic: scanning, metadata, previews, thumbnails, session database, decisions, tags, filters, operation plans, journal and undo, XMP sidecars. No GPUI dependency; testable without a window. |
| `ui` | GPUI views, actions and keybindings. Thin: renders state and dispatches into core. |
| `app` | The binary that wires the two together. |

Other docs: [CONTRIBUTING.md](CONTRIBUTING.md) (PR checks), [CLAUDE.md](CLAUDE.md)
(architecture, safety and Rust conventions), [docs/open-issues.md](docs/open-issues.md),
[docs/spikes/](docs/spikes/) (research notes, e.g. XMP). Parallel task workflow:
`scripts/wt.sh` and `docs/tasks/`.

## License

[GPL-3.0](LICENSE)
