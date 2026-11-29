# Spike 1b — XMP read/write

Status: **recommendation, for discussion before any dependency lands.** Spike code: `spikes/xmp/xmp_spike.py` (stdlib only, outside the Rust workspace, not for merge as production code). It is on branch `step-1b-spike-xmp`, not on this docs-only branch.

## What was checked

| Question | Result |
| --- | --- |
| Read embedded XMP from a JPEG (APP1 segment with `http://ns.adobe.com/xap/1.0/`) | Works. Three real camera JPEGs on the maintainer's machine parse as well-formed XML (packets of 5.5 KB and 12 KB). Only element names were inspected, no values. |
| Read embedded XMP from DNG (TIFF tag 700, BYTE) | Works on a synthetic little-endian TIFF. **Not yet tested on a real DNG.** |
| Write a minimal sidecar with `xmp:Rating`, `xmp:Label`, `dc:subject` | Works. Round-trip through a parser gives back rating, label and keywords (escaping of `&` checked). |
| Lightroom / digiKam / darktable read the sidecar | **Not verified.** None of the three is installed on the test machine. This is the main open item. |
| Sidecar naming: `IMG_0001.xmp` vs `IMG_0001.RAF.xmp` | **Not verified.** Needs the real apps. Our current belief: Lightroom uses the base name (`IMG_0001.xmp`); darktable appends the extension. Confirm both before choosing. |

## Candidates

| Option | Pros | Cons | Verdict |
| --- | --- | --- | --- |
| `xmp_toolkit` (binding to Adobe XMP SDK) | Full spec coverage, what Adobe apps use | C++ build on Windows, macOS and Linux in CI; heavy; more unsafe-adjacent surface; hard to debug for a new Rust maintainer | Reject for MVP |
| `quick-xml` + our own small model | Small, fast, pure Rust, easy to test; we only need about six properties | We own the spec subset; must handle the xpacket wrapper and namespaces ourselves | **Recommended** |
| Our own writer and reader with no dependency | No new dependency at all | Hand-written XML parsing is error-prone | Fallback if `quick-xml` is refused |
| `kamadak-exif` (EXIF, for Step 4) | Pure Rust, reads EXIF from JPEG, TIFF and RAW containers | Does not read or write XMP | Recommended for Step 4, decided separately |

## Recommendation

1. Use `quick-xml` for XMP reading and writing, with a small typed model in `sortie-core` covering `xmp:Rating`, `xmp:Label` and `dc:subject`. Unknown properties are preserved on rewrite, so we never drop what another tool wrote.
2. Sidecars only (decision already taken in CLAUDE.md). Originals are never opened for writing.
3. Before Step 9e writes any sidecar, run the three manual checks: open a test folder with a sidecar in Lightroom, digiKam and darktable, and record which filename each one reads.
4. Read tag 700 from DNG in Step 4 (metadata reading) with a real file.

## Dependency request (to approve before it lands)

- `quick-xml` — XML reader/writer. Needed for XMP. Small, widely used, no C code.
- `kamadak-exif` — EXIF reader. Needed in Step 4, not in Phase A.

No dependency is added by this spike.
