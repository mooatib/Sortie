//! RAW previews: finds the JPEG embedded in a DNG or Fuji RAF and decodes it.
//!
//! Only the needed byte ranges are read, never the whole RAW. Every offset and length is
//! checked against the file length first, so truncated or hostile files give an error
//! (or no candidate) rather than a panic or a huge allocation.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use image::metadata::Orientation;

use super::decode::{Pixels, decode_bytes};
use crate::error::PreviewError;

/// Magic bytes at the start of every Fuji RAF file.
const RAF_MAGIC: &[u8; 16] = b"FUJIFILMCCD-RAW ";
/// Byte offset of the (big-endian) JPEG offset and length fields in a RAF header.
const RAF_JPEG_OFFSET_AT: usize = 84;
const RAF_JPEG_LENGTH_AT: usize = 88;
/// Size of the RAF header bytes we need to read.
const RAF_HEADER_LEN: usize = 92;

/// An embedded JPEG larger than this is skipped (also bounds the allocation).
const MAX_JPEG_BYTES: u64 = 64 * 1024 * 1024;
/// Deepest SubIFD nesting followed.
const MAX_DEPTH: u32 = 4;
/// Most IFDs visited per file.
const MAX_IFDS: usize = 32;
/// Most values read from one tag (SubIFD lists are tiny; this only guards hostile files).
const MAX_VALUES: u32 = 256;

const TAG_COMPRESSION: u16 = 259;
const TAG_STRIP_OFFSETS: u16 = 273;
const TAG_ORIENTATION: u16 = 274;
const TAG_STRIP_BYTE_COUNTS: u16 = 279;
const TAG_SUB_IFDS: u16 = 330;
const TAG_JPEG_OFFSET: u16 = 513;
const TAG_JPEG_LENGTH: u16 = 514;

const TYPE_SHORT: u16 = 3;
const TYPE_LONG: u16 = 4;

/// Decodes the embedded JPEG preview of a `.dng` or `.raf` file.
pub fn decode_raw(path: &Path) -> Result<Pixels, PreviewError> {
    let io_err = |source| PreviewError::Io {
        path: path.to_path_buf(),
        source,
    };
    let malformed = || PreviewError::MalformedContainer {
        path: path.to_path_buf(),
    };

    let is_raf = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("raf"));

    let mut source = Source::open(path).map_err(io_err)?;
    if is_raf {
        let (offset, length) = raf_jpeg_range(&mut source)
            .map_err(io_err)?
            .ok_or_else(malformed)?;
        let jpeg = source
            .read_range(offset, length)
            .map_err(io_err)?
            .ok_or_else(malformed)?;
        if !jpeg.starts_with(&[0xFF, 0xD8]) {
            return Err(malformed());
        }
        return decode_bytes(path, &jpeg, None);
    }

    let tiff = read_tiff(&mut source)
        .map_err(io_err)?
        .ok_or_else(malformed)?;
    for candidate in &tiff.candidates {
        let Some(jpeg) = source
            .read_range(candidate.offset, candidate.length)
            .map_err(io_err)?
        else {
            continue;
        };
        if !jpeg.starts_with(&[0xFF, 0xD8]) {
            continue;
        }
        // A candidate that does not decode (e.g. the lossless raster) is skipped.
        if let Ok(pixels) = decode_bytes(path, &jpeg, tiff.orientation) {
            return Ok(pixels);
        }
    }
    Err(PreviewError::NoEmbeddedPreview {
        path: path.to_path_buf(),
    })
}

/// A file opened for ranged reads that remembers its length for bounds checks.
struct Source {
    file: File,
    len: u64,
}

impl Source {
    fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        Ok(Self { file, len })
    }

    /// Reads `length` bytes at `offset`. `None` if the range leaves the file or is
    /// bigger than `MAX_JPEG_BYTES`, so no allocation is sized from untrusted input
    /// before it is checked.
    fn read_range(&mut self, offset: u64, length: u64) -> io::Result<Option<Vec<u8>>> {
        let Some(end) = offset.checked_add(length) else {
            return Ok(None);
        };
        if end > self.len || length > MAX_JPEG_BYTES {
            return Ok(None);
        }
        self.file.seek(SeekFrom::Start(offset))?;
        // `length` is bounded by the file size and the cap, so this fits in memory and usize.
        let mut buf = vec![0u8; length as usize];
        self.file.read_exact(&mut buf)?;
        Ok(Some(buf))
    }
}

/// Offset and length of the JPEG in a RAF header, or `None` if the header is wrong.
fn raf_jpeg_range(source: &mut Source) -> io::Result<Option<(u64, u64)>> {
    let Some(header) = source.read_range(0, RAF_HEADER_LEN as u64)? else {
        return Ok(None);
    };
    if &header[..RAF_MAGIC.len()] != RAF_MAGIC {
        return Ok(None);
    }
    let be = |at: usize| {
        u64::from(u32::from_be_bytes([
            header[at],
            header[at + 1],
            header[at + 2],
            header[at + 3],
        ]))
    };
    Ok(Some((be(RAF_JPEG_OFFSET_AT), be(RAF_JPEG_LENGTH_AT))))
}

/// A byte range of the file that may hold a JPEG.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Candidate {
    offset: u64,
    length: u64,
}

/// What the TIFF walk found.
struct TiffInfo {
    /// Largest first.
    candidates: Vec<Candidate>,
    /// Orientation of IFD0, if present and valid.
    orientation: Option<Orientation>,
}

#[derive(Clone, Copy)]
enum Endian {
    Little,
    Big,
}

impl Endian {
    fn u16(self, b: [u8; 2]) -> u16 {
        match self {
            Endian::Little => u16::from_le_bytes(b),
            Endian::Big => u16::from_be_bytes(b),
        }
    }
    fn u32(self, b: [u8; 4]) -> u32 {
        match self {
            Endian::Little => u32::from_le_bytes(b),
            Endian::Big => u32::from_be_bytes(b),
        }
    }
}

/// One 12-byte IFD entry.
struct Entry {
    tag: u16,
    kind: u16,
    count: u32,
    /// The 4-byte value/offset field.
    field: [u8; 4],
}

/// The decoded contents of one IFD.
struct Ifd {
    entries: Vec<Entry>,
    next: u32,
}

/// Walks the TIFF structure. `None` if the header is not TIFF.
fn read_tiff(source: &mut Source) -> io::Result<Option<TiffInfo>> {
    let Some(header) = source.read_range(0, 8)? else {
        return Ok(None);
    };
    let endian = match &header[..4] {
        b"II*\0" => Endian::Little,
        b"MM\0*" => Endian::Big,
        _ => return Ok(None),
    };
    let ifd0 = u64::from(endian.u32([header[4], header[5], header[6], header[7]]));

    let mut candidates: Vec<Candidate> = Vec::new();
    let mut orientation = None;
    let mut visited: HashSet<u64> = HashSet::new();
    // Work list of (IFD offset, depth). Next-IFD links stay at the same depth.
    let mut pending = vec![(ifd0, 0u32)];
    let mut first = true;

    while let Some((offset, depth)) = pending.pop() {
        // `insert` is false for an offset seen before: that is how loops end.
        if visited.len() >= MAX_IFDS || !visited.insert(offset) {
            continue;
        }
        let Some(ifd) = read_ifd(source, endian, offset)? else {
            first = false;
            continue;
        };

        let mut compression = None;
        let (mut jpeg_offset, mut jpeg_length) = (None, None);
        let (mut strip_offsets, mut strip_counts) = (Vec::new(), Vec::new());
        for entry in &ifd.entries {
            match entry.tag {
                TAG_COMPRESSION => compression = first_value(source, endian, entry)?,
                TAG_JPEG_OFFSET => jpeg_offset = first_value(source, endian, entry)?,
                TAG_JPEG_LENGTH => jpeg_length = first_value(source, endian, entry)?,
                TAG_STRIP_OFFSETS => strip_offsets = values(source, endian, entry)?,
                TAG_STRIP_BYTE_COUNTS => strip_counts = values(source, endian, entry)?,
                TAG_ORIENTATION if first => {
                    orientation = first_value(source, endian, entry)?
                        .and_then(|v| u8::try_from(v).ok())
                        .and_then(Orientation::from_exif);
                }
                TAG_SUB_IFDS if depth < MAX_DEPTH => {
                    for sub in values(source, endian, entry)? {
                        pending.push((u64::from(sub), depth + 1));
                    }
                }
                _ => {}
            }
        }
        first = false;

        if let (Some(o), Some(l)) = (jpeg_offset, jpeg_length) {
            candidates.push(Candidate {
                offset: u64::from(o),
                length: u64::from(l),
            });
        }
        // Only single-strip JPEG data is a whole JPEG; compression 6 is old-style, 7 is new.
        if matches!(compression, Some(6 | 7))
            && let ([o], [l]) = (strip_offsets.as_slice(), strip_counts.as_slice())
        {
            candidates.push(Candidate {
                offset: u64::from(*o),
                length: u64::from(*l),
            });
        }
        if ifd.next != 0 {
            pending.push((u64::from(ifd.next), depth));
        }
    }

    candidates.retain(|c| c.length >= 2);
    candidates.sort_by(|a, b| b.length.cmp(&a.length).then(a.offset.cmp(&b.offset)));
    candidates.dedup();
    Ok(Some(TiffInfo {
        candidates,
        orientation,
    }))
}

/// Reads one IFD. `None` if it does not fit inside the file.
fn read_ifd(source: &mut Source, endian: Endian, offset: u64) -> io::Result<Option<Ifd>> {
    let Some(count_bytes) = source.read_range(offset, 2)? else {
        return Ok(None);
    };
    let count = u64::from(endian.u16([count_bytes[0], count_bytes[1]]));
    // Entries plus the 4-byte next-IFD pointer.
    let Some(body) = source.read_range(offset + 2, count * 12 + 4)? else {
        return Ok(None);
    };
    let entries = body[..(count as usize) * 12]
        .as_chunks::<12>()
        .0
        .iter()
        .map(|c| Entry {
            tag: endian.u16([c[0], c[1]]),
            kind: endian.u16([c[2], c[3]]),
            count: endian.u32([c[4], c[5], c[6], c[7]]),
            field: [c[8], c[9], c[10], c[11]],
        })
        .collect();
    let n = body.len();
    let next = endian.u32([body[n - 4], body[n - 3], body[n - 2], body[n - 1]]);
    Ok(Some(Ifd { entries, next }))
}

/// The values of a SHORT or LONG entry (empty for other types or on any bounds problem).
fn values(source: &mut Source, endian: Endian, entry: &Entry) -> io::Result<Vec<u32>> {
    let size: u64 = match entry.kind {
        TYPE_SHORT => 2,
        TYPE_LONG => 4,
        _ => return Ok(Vec::new()),
    };
    if entry.count == 0 || entry.count > MAX_VALUES {
        return Ok(Vec::new());
    }
    let total = size * u64::from(entry.count);
    // Up to 4 bytes of data live inside the entry; more is stored elsewhere.
    let data = if total <= 4 {
        entry.field[..total as usize].to_vec()
    } else {
        let at = u64::from(endian.u32(entry.field));
        match source.read_range(at, total)? {
            Some(bytes) => bytes,
            None => return Ok(Vec::new()),
        }
    };
    Ok(data
        .chunks_exact(size as usize)
        .map(|c| {
            if size == 2 {
                u32::from(endian.u16([c[0], c[1]]))
            } else {
                endian.u32([c[0], c[1], c[2], c[3]])
            }
        })
        .collect())
}

fn first_value(source: &mut Source, endian: Endian, entry: &Entry) -> io::Result<Option<u32>> {
    Ok(values(source, endian, entry)?.first().copied())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::{decode, is_supported};
    use image::ImageEncoder;
    use std::path::PathBuf;

    /// A plain JPEG of the given size (no EXIF).
    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut out)
            .write_image(
                &vec![100u8; (width * height * 3) as usize],
                width,
                height,
                image::ExtendedColorType::Rgb8,
            )
            .expect("encode jpeg fixture");
        out
    }

    fn put16(big: bool, v: u16) -> [u8; 2] {
        if big {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }
    fn put32(big: bool, v: u32) -> [u8; 4] {
        if big {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }

    /// TIFF header pointing at an IFD0 placed at byte 8.
    fn header(big: bool) -> Vec<u8> {
        let mut out = if big {
            b"MM\0*".to_vec()
        } else {
            b"II*\0".to_vec()
        };
        out.extend_from_slice(&put32(big, 8));
        out
    }

    /// One IFD: entries are `(tag, type, count, value)`; a SHORT value is written as u16.
    fn ifd(big: bool, entries: &[(u16, u16, u32, u32)], next: u32) -> Vec<u8> {
        let mut out = put16(big, entries.len() as u16).to_vec();
        for &(tag, kind, count, value) in entries {
            out.extend_from_slice(&put16(big, tag));
            out.extend_from_slice(&put16(big, kind));
            out.extend_from_slice(&put32(big, count));
            if kind == TYPE_SHORT {
                out.extend_from_slice(&put16(big, value as u16));
                out.extend_from_slice(&[0, 0]);
            } else {
                out.extend_from_slice(&put32(big, value));
            }
        }
        out.extend_from_slice(&put32(big, next));
        out
    }

    fn ifd_len(entries: usize) -> u32 {
        2 + entries as u32 * 12 + 4
    }

    /// DNG whose IFD0 points at a JPEG with tags 513/514, in either byte order.
    fn dng_interchange(big: bool, jpeg: &[u8], orientation: Option<u16>) -> Vec<u8> {
        let mut entries = vec![];
        if let Some(o) = orientation {
            entries.push((TAG_ORIENTATION, TYPE_SHORT, 1, u32::from(o)));
        }
        let data_at = 8 + ifd_len(entries.len() + 2);
        entries.push((TAG_JPEG_OFFSET, TYPE_LONG, 1, data_at));
        entries.push((TAG_JPEG_LENGTH, TYPE_LONG, 1, jpeg.len() as u32));
        let mut out = header(big);
        out.extend(ifd(big, &entries, 0));
        out.extend_from_slice(jpeg);
        out
    }

    /// DNG whose IFD0 holds the JPEG as a single strip with the given compression.
    fn dng_strip(big: bool, jpeg: &[u8], compression: u16) -> Vec<u8> {
        let data_at = 8 + ifd_len(3);
        let entries = [
            (TAG_COMPRESSION, TYPE_SHORT, 1, u32::from(compression)),
            (TAG_STRIP_OFFSETS, TYPE_LONG, 1, data_at),
            (TAG_STRIP_BYTE_COUNTS, TYPE_LONG, 1, jpeg.len() as u32),
        ];
        let mut out = header(big);
        out.extend(ifd(big, &entries, 0));
        out.extend_from_slice(jpeg);
        out
    }

    /// DNG with a main raster (undecodable, bigger) in IFD0 and the preview in a SubIFD.
    fn dng_subifd(big: bool, raster: &[u8], preview: &[u8]) -> Vec<u8> {
        let ifd0_len = ifd_len(4);
        let sub_at = 8 + ifd0_len;
        let raster_at = sub_at + ifd_len(3);
        let preview_at = raster_at + raster.len() as u32;
        let ifd0 = [
            (TAG_COMPRESSION, TYPE_SHORT, 1, 7),
            (TAG_STRIP_OFFSETS, TYPE_LONG, 1, raster_at),
            (TAG_STRIP_BYTE_COUNTS, TYPE_LONG, 1, raster.len() as u32),
            (TAG_SUB_IFDS, TYPE_LONG, 1, sub_at),
        ];
        let sub = [
            (TAG_COMPRESSION, TYPE_SHORT, 1, 7),
            (TAG_STRIP_OFFSETS, TYPE_LONG, 1, preview_at),
            (TAG_STRIP_BYTE_COUNTS, TYPE_LONG, 1, preview.len() as u32),
        ];
        let mut out = header(big);
        out.extend(ifd(big, &ifd0, 0));
        out.extend(ifd(big, &sub, 0));
        out.extend_from_slice(raster);
        out.extend_from_slice(preview);
        out
    }

    fn raf(jpeg: &[u8], offset: u32, length: u32) -> Vec<u8> {
        let mut out = RAF_MAGIC.to_vec();
        out.resize(RAF_JPEG_OFFSET_AT, 0);
        out.extend_from_slice(&offset.to_be_bytes());
        out.extend_from_slice(&length.to_be_bytes());
        out.resize(160, 0);
        out.extend_from_slice(jpeg);
        out
    }

    fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("write fixture");
        path
    }

    fn size(path: &Path) -> (u32, u32) {
        let p = decode(path).expect("decode");
        (p.width, p.height)
    }

    #[test]
    fn raf_embedded_jpeg_has_correct_size() {
        let dir = tempfile::tempdir().expect("tempdir");
        let j = jpeg(8, 6);
        let path = write(dir.path(), "a.RAF", &raf(&j, 160, j.len() as u32));
        assert_eq!(size(&path), (8, 6));
    }

    #[test]
    fn raf_range_beyond_eof_is_malformed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let j = jpeg(8, 6);
        let path = write(dir.path(), "a.raf", &raf(&j, 160, j.len() as u32 + 10));
        assert!(matches!(
            decode(&path),
            Err(PreviewError::MalformedContainer { .. })
        ));
        let path = write(dir.path(), "b.raf", &raf(&j, u32::MAX, u32::MAX));
        assert!(matches!(
            decode(&path),
            Err(PreviewError::MalformedContainer { .. })
        ));
    }

    #[test]
    fn raf_with_wrong_magic_is_malformed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = write(dir.path(), "a.raf", &[0u8; 200]);
        assert!(matches!(
            decode(&path),
            Err(PreviewError::MalformedContainer { .. })
        ));
    }

    #[test]
    fn dng_interchange_tags_in_both_byte_orders() {
        let dir = tempfile::tempdir().expect("tempdir");
        for big in [false, true] {
            let path = write(
                dir.path(),
                "a.dng",
                &dng_interchange(big, &jpeg(10, 4), None),
            );
            assert_eq!(size(&path), (10, 4), "big_endian={big}");
        }
    }

    #[test]
    fn dng_strip_with_compression_7_and_6() {
        let dir = tempfile::tempdir().expect("tempdir");
        for (big, compression) in [(false, 7), (true, 6)] {
            let path = write(
                dir.path(),
                "a.DNG",
                &dng_strip(big, &jpeg(7, 5), compression),
            );
            assert_eq!(size(&path), (7, 5));
        }
    }

    #[test]
    fn dng_strip_with_other_compression_is_ignored() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = write(dir.path(), "a.dng", &dng_strip(false, &jpeg(7, 5), 1));
        assert!(matches!(
            decode(&path),
            Err(PreviewError::NoEmbeddedPreview { .. })
        ));
    }

    #[test]
    fn dng_preview_in_subifd_skips_undecodable_larger_candidate() {
        let dir = tempfile::tempdir().expect("tempdir");
        // Starts with SOI but is not a decodable JPEG, and is larger than the preview.
        let mut raster = vec![0xFF, 0xD8];
        raster.extend(std::iter::repeat_n(0x55, 5000));
        for big in [false, true] {
            let path = write(dir.path(), "a.dng", &dng_subifd(big, &raster, &jpeg(6, 3)));
            assert_eq!(size(&path), (6, 3));
        }
    }

    #[test]
    fn dng_largest_candidate_wins() {
        let dir = tempfile::tempdir().expect("tempdir");
        // IFD0 has a small JPEG via 513/514 and a bigger one as strip, in one file.
        let (small, large) = (jpeg(4, 4), jpeg(32, 32));
        let data_at = 8 + ifd_len(5);
        let entries = [
            (TAG_COMPRESSION, TYPE_SHORT, 1, 7),
            (
                TAG_STRIP_OFFSETS,
                TYPE_LONG,
                1,
                data_at + small.len() as u32,
            ),
            (TAG_STRIP_BYTE_COUNTS, TYPE_LONG, 1, large.len() as u32),
            (TAG_JPEG_OFFSET, TYPE_LONG, 1, data_at),
            (TAG_JPEG_LENGTH, TYPE_LONG, 1, small.len() as u32),
        ];
        let mut bytes = header(false);
        bytes.extend(ifd(false, &entries, 0));
        bytes.extend_from_slice(&small);
        bytes.extend_from_slice(&large);
        let path = write(dir.path(), "a.dng", &bytes);
        assert_eq!(size(&path), (32, 32));
    }

    #[test]
    fn dng_ifd_loop_terminates() {
        let dir = tempfile::tempdir().expect("tempdir");
        // IFD0 has no preview and its next-IFD pointer refers to itself.
        let mut bytes = header(false);
        bytes.extend(ifd(false, &[(TAG_COMPRESSION, TYPE_SHORT, 1, 1)], 8));
        let path = write(dir.path(), "a.dng", &bytes);
        assert!(matches!(
            decode(&path),
            Err(PreviewError::NoEmbeddedPreview { .. })
        ));
        // A SubIFD that points back at IFD0.
        let mut bytes = header(true);
        bytes.extend(ifd(true, &[(TAG_SUB_IFDS, TYPE_LONG, 1, 8)], 0));
        let path = write(dir.path(), "b.dng", &bytes);
        assert!(matches!(
            decode(&path),
            Err(PreviewError::NoEmbeddedPreview { .. })
        ));
    }

    #[test]
    fn dng_without_jpeg_has_no_embedded_preview() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut bytes = header(false);
        bytes.extend(ifd(false, &[], 0));
        let path = write(dir.path(), "a.dng", &bytes);
        assert!(matches!(
            decode(&path),
            Err(PreviewError::NoEmbeddedPreview { .. })
        ));
    }

    #[test]
    fn dng_not_tiff_is_malformed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = write(dir.path(), "a.dng", b"definitely not a tiff file");
        assert!(matches!(
            decode(&path),
            Err(PreviewError::MalformedContainer { .. })
        ));
    }

    #[test]
    fn dng_orientation_from_ifd0_is_applied() {
        let dir = tempfile::tempdir().expect("tempdir");
        // Orientation 6 swaps the sides of the plain 10x4 JPEG.
        for big in [false, true] {
            let path = write(
                dir.path(),
                "a.dng",
                &dng_interchange(big, &jpeg(10, 4), Some(6)),
            );
            assert_eq!(size(&path), (4, 10));
        }
    }

    #[test]
    fn every_truncation_of_synthetic_raws_never_panics() {
        let dir = tempfile::tempdir().expect("tempdir");
        let j = jpeg(8, 6);
        let cases = [
            ("t.dng", dng_interchange(false, &j, Some(6))),
            ("t.dng", dng_subifd(true, &[0xFF, 0xD8, 1, 2, 3], &j)),
            ("t.raf", raf(&j, 160, j.len() as u32)),
        ];
        for (name, bytes) in &cases {
            let path = dir.path().join(name);
            for len in 0..=bytes.len() {
                std::fs::write(&path, &bytes[..len]).expect("write truncated");
                // Either outcome is fine; reaching the next line means no panic.
                let result = decode(&path);
                if len == bytes.len() {
                    assert!(result.is_ok());
                }
            }
        }
    }

    #[test]
    fn huge_hostile_lengths_do_not_allocate_or_panic() {
        let dir = tempfile::tempdir().expect("tempdir");
        let entries = [
            (TAG_JPEG_OFFSET, TYPE_LONG, 1, u32::MAX),
            (TAG_JPEG_LENGTH, TYPE_LONG, 1, u32::MAX),
            (TAG_SUB_IFDS, TYPE_LONG, 5000, u32::MAX),
        ];
        let mut bytes = header(false);
        bytes.extend(ifd(false, &entries, u32::MAX));
        let path = write(dir.path(), "a.dng", &bytes);
        assert!(matches!(
            decode(&path),
            Err(PreviewError::NoEmbeddedPreview { .. })
        ));
    }

    #[test]
    fn supported_extensions_include_raw_in_any_case() {
        for name in ["a.dng", "a.DNG", "a.raf", "a.Raf", "a.jpg"] {
            assert!(is_supported(Path::new(name)), "{name}");
        }
        for name in ["a.cr2", "a.nef", "a.arw", "a"] {
            assert!(!is_supported(Path::new(name)), "{name}");
        }
    }
}
