# Sortie — Product Definition & Functional Scope

Oct 7, 2026 · @Axel

## Product vision

Sortie is a desktop app that turns a messy folder of hundreds or thousands of files into a sorted, tagged and cleanly organized set in one sitting. Photography is the primary use case; any folder of files is the secondary one.

**Problem.** Sorting a large folder with the OS file explorer is slow: previews are small, there is no quick way to mark files to keep or reject, metadata (date, camera, size) is hidden, and moving files into a meaningful structure is manual, file by file.

**Target users.**

- Amateur and semi-pro photographers emptying a memory card or a phone backup
- Anyone with a cluttered folder (Downloads, scans, documents) who wants to tag and file it

**Value proposition.** Review files one by one at full size, decide fast with the keyboard, tag them, then let the app move, rename and clean everything in a single batch action, safely and reversibly.

**Product principles.**

- Keyboard-first: a decision per file in under a second
- Non-destructive until the user presses Process; every change is previewed first
- Local and offline: files never leave the computer
- Open source (GPL-3.0) and cross-platform: Windows, macOS and Linux

## Core workflow

A session runs in five steps, from the top-left of the screen to the bottom-right. Nothing on disk changes until step 5.

1. **Source and output** — pick the folder to sort, then the output strategy: move or copy files to another folder, or organize the folder in place.
2. **Filter** — narrow the list by metadata: date range, file type, camera, size, existing tags.
3. **Review and cull** — step through files in the large viewer; mark each one Keep, Reject or leave it Undecided.
4. **Tag** — add tags, a star rating or a colour label to the current file or to a multi-selection.
5. **Process** — preview the planned operations, then apply them: move, copy or reorganize kept files according to the output strategy, rename them, write tags into the files, send rejected files to a reject folder or the OS trash.

Users loop between steps 2 and 4 as often as needed; a typical photo session is several passes (rough cull, then fine selection, then tagging).

## Screen layout

The app is a single window built around the photo (changed on 2026-12-28 after the UI review; the earlier design had three columns).

- **Top bar:** source folder menu (open a folder, include subfolders, last 10 folders), decision counts that also filter by decision, Filter, view switch (Photo, Grid, List), theme, help and Process.
- **Filter row:** opens under the top bar; rating, label and tag.
- **Centre:** the photo with its filmstrip, or the full grid or list. The decision bar (Keep, Reject, Undecided, stars, labels) stays under it in every view.
- **Right panel:** tags first, then photo details.

Process is the only action that touches files on disk. The zone names in the table below follow the original mockup.

## Functional requirements

The requirements below are grouped by mockup zone. Priority: **Must** = MVP, **Should** = version 1.x, **Could** = later.

| ID | Zone | Requirement | Priority |
| --- | --- | --- | --- |
| SRC-01 | Source | Choose the folder to sort with a folder picker or by drag-and-drop | Must |
| SRC-02 | Source | Option to include subfolders | Must |
| SRC-03 | Source | Read existing tags, ratings and labels from the files (XMP, IPTC, EXIF) when loading | Must |
| SRC-04 | Source | Remember the last 10 source folders | Should |
| SRC-05 | Source | Detect a plugged-in memory card or phone as a source | Could |
| OUT-01 | Output strategy | Choose the strategy: Copy to a folder, Move to a folder, or Organize in place; default is Copy | Must |
| OUT-02 | Output strategy | For Copy or Move, choose the target folder | Must |
| OUT-03 | Output strategy | Define a folder pattern from tokens, e.g. `{year}/{month}-{day} {tag}`, applied in the target folder or inside the source folder | Must |
| OUT-04 | Output strategy | Define a rename pattern, e.g. `{date}_{counter}.{ext}` | Should |
| FLT-01 | Filters | Filter by file type (JPEG, RAW, PNG, video, PDF, other) | Must |
| FLT-02 | Filters | Filter by date range (EXIF capture date, else file modified date) | Must |
| FLT-03 | Filters | Filter by decision status: Keep, Reject, Undecided | Must |
| FLT-04 | Filters | Filter by tag, rating and colour label | Must |
| FLT-05 | Filters | Filter by camera, lens, ISO, focal length | Should |
| FLT-06 | Filters | Filter by file size and resolution | Should |
| FLT-07 | Filters | Combine filters (AND) and save a combination as a preset | Could |
| FLT-08 | Filters | Flag likely duplicates and near-identical burst shots | Could |
| TAG-01 | Tags | Mark the current file Keep or Reject with one key | Must |
| TAG-02 | Tags | Add or remove free-text tags, with autocomplete from existing tags | Must |
| TAG-03 | Tags | Set a 0–5 star rating and a colour label | Must |
| TAG-04 | Tags | Apply tags and ratings to a multi-selection at once | Must |
| TAG-05 | Tags | Store tags, ratings and labels in the app database as the user works | Must |
| TAG-06 | Tags | Write tags, ratings and labels as XMP sidecar files on Process, for every format; original files are never modified | Must |
| TAG-09 | Tags | Write tags, ratings and labels embedded in the files (XMP/IPTC for JPEG, TIFF, PNG, DNG) | Could |
| TAG-07 | Tags | Assign tags to number keys for one-key tagging | Should |
| TAG-08 | Tags | Detect files whose metadata changed outside the app and let the user pick which version to keep | Should |
| INF-01 | File info | Show name, path, size, type, dimensions, dates | Must |
| INF-02 | File info | Show EXIF data for photos: camera, lens, exposure, ISO, GPS | Must |
| INF-03 | File info | Show the file's current tags, rating and decision | Must |
| VWR-01 | Viewer | Display the selected file large, fitted to the panel | Must |
| VWR-02 | Viewer | Previous / next with arrow keys, preloading neighbours for instant display | Must |
| VWR-03 | Viewer | Zoom to 100% and pan to check sharpness | Must |
| VWR-04 | Viewer | Preview RAW files through their embedded JPEG; DNG and Fuji RAF first | Must |
| VWR-05 | Viewer | Play video, show the first page of PDFs; generic icon for other types | Should |
| VWR-06 | Viewer | Side-by-side compare of 2–4 files | Could |
| SRT-01 | Sort by | Sort the list by name, capture date, modified date, size, type; sorting orders only, it never groups | Must |
| SRT-02 | Sort by | Sort by rating or decision status; ascending or descending | Should |
| LST-01 | File list | Show the filtered files as thumbnails or as a detailed list | Must |
| LST-02 | File list | Show decision, rating and tag badges on each item | Must |
| LST-03 | File list | Single, Ctrl/Cmd and Shift multi-selection; selection drives the viewer | Must |
| LST-04 | File list | Counters: total, kept, rejected, undecided | Must |
| PRC-01 | Process | Show a preview of every planned operation before running | Must |
| PRC-02 | Process | Apply the output strategy to the kept files (or the current selection): copy, move or reorganize in place, using the folder and rename patterns | Must |
| PRC-03 | Process | Move rejected files to a `_rejected` folder, never hard-delete | Must |
| PRC-04 | Process | Show progress, allow cancel, report errors per file | Must |
| PRC-05 | Process | Undo the last processing run | Must |
| PRC-06 | Process | Export a CSV log of the operations | Could |
| SES-01 | Session | Auto-save decisions and tags so work survives closing the app | Must |
| SES-02 | Session | Full keyboard shortcut set, shown in a help overlay | Must |

## Non-functional requirements

These are proposed targets; validate them against a real 5,000-photo folder once a prototype exists.

| Area | Target |
| --- | --- |
| Performance | Open a 5,000-file folder and show first thumbnails in under 3 s; next/previous image in under 100 ms |
| Scale | Handle folders of 50,000 files without freezing the UI (background thumbnail generation, cache) |
| Safety | No file is deleted or overwritten without the Process preview; name collisions get a suffix, never an overwrite |
| Reliability | Decisions and tags auto-saved within 1 s; a crash loses no review work |
| Interoperability | Tags written as standard XMP sidecars so Lightroom, digiKam, darktable and the OS file explorer can read them |
| Privacy | Fully offline; no account; no telemetry without opt-in |
| Platforms | Windows 10+, macOS and Linux from the first release, with the same features on all three |
| Open source | Public repository, GPL-3.0 licence, contribution guide and issue tracker from day one |
| Accessibility | Every action reachable by keyboard; readable in light and dark themes |
| Localisation | English and French UI |

## Scope

The MVP is the full cull-tag-process loop for photos in one folder; everything else waits.

**In the MVP (all Must requirements)**

- Source folder and output strategy: copy, move or organize in place, with a folder pattern
- Filters by type, date, decision, tag, rating
- Viewer with keyboard navigation, zoom, RAW preview
- Keep / Reject, tags, ratings, colour labels, batch tagging
- Tags stored in the app and written as XMP sidecar files
- Thumbnail list, sorting, counters
- Process with preview, progress, undo and safe rejection (`_rejected` folder)
- Auto-saved sessions and keyboard shortcuts
- Builds for Windows, macOS and Linux

**Later (Should and Could)**

- Rename patterns, metadata conflict handling, tags embedded in files
- Camera and lens filters, filter presets, duplicate and burst detection
- Compare view, video and PDF preview, device auto-detection

**Out of scope**

- Photo editing or retouching (exposure, crop, filters)
- Cloud storage, sync or sharing
- A permanent photo library or catalogue across folders (Lightroom-style)
- AI auto-tagging or face recognition (possible future idea, not planned)
- Mobile app

## Decisions

| Topic | Decision |
| --- | --- |
| Platforms | Windows, macOS and Linux |
| Distribution | Open-source project |
| Licence | GPL-3.0: derivatives must stay open source |
| Tech stack | Rust + GPUI, one codebase for the three platforms |
| Tag storage | In the app database (stored in the app data directory, never in the user's folder) and written as XMP sidecars |
| Tag writing | Written into files only when Process runs, never while tagging |
| RAW formats | DNG and Fuji RAF first; other RAW formats later |
| Writing tags to files | XMP sidecars only for the MVP; original files are never modified. Embedded XMP/IPTC later |
| Rejected files | Moved to a `_rejected` folder (undoable on all platforms), not the OS trash |
| Moves across drives | Copy, verify, then send the original to the OS trash |
| Undo | Every processing run can be undone (PRC-05 is a Must) |
| Output | User picks the strategy: copy or move to another folder, or organize the source folder in place |
| Sort by | Orders the list only; no grouping |

## Open questions

- [x] Rejected files: a `_rejected` folder (decided Nov 29, 2026).
- [x] Tech stack: Rust + GPUI (decided Nov 29, 2026).
- [ ] Sidecar naming: `IMG_0001.xmp` or `IMG_0001.RAF.xmp` when a JPEG and a RAW share a base name.
- [x] Location of `_rejected`: directly inside the source folder, flat, whatever the output strategy (decided Dec 9, 2026).

The build order is in `implementation-plan.md`.
