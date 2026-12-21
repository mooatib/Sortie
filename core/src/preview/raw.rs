use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use image::metadata::Orientation;

use super::decode::{Pixels, decode_bytes};
use crate::error::PreviewError;

const RAF_MAGIC: &[u8; 16] = b"FUJIFILMCCD-RAW ";
const RAF_JPEG_OFFSET_AT: usize = 84;
const RAF_JPEG_LENGTH_AT: usize = 88;
const RAF_HEADER_LEN: usize = 92;

const TIFF_HEADER_LEN: usize = 8;
const IFD_COUNT_LEN: usize = 2;
const IFD_ENTRY_LEN: usize = 12;
const IFD_NEXT_LEN: usize = 4;
const TIFF_LITTLE_ENDIAN: &[u8; 4] = b"II*\0";
const TIFF_BIG_ENDIAN: &[u8; 4] = b"MM\0*";
const EXIF_PREFIX: &[u8; 6] = b"Exif\0\0";
const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];

const MAX_JPEG_BYTES: u64 = 64 * 1024 * 1024;
const MAX_MARKER_HOPS: usize = 64;
const MAX_DEPTH: u32 = 4;
const MAX_IFDS: usize = 32;
const MAX_VALUES: u32 = 256;

const TAG_COMPRESSION: u16 = 259;
const TAG_PHOTOMETRIC: u16 = 262;
const TAG_STRIP_OFFSETS: u16 = 273;
const TAG_ORIENTATION: u16 = 274;
const TAG_STRIP_BYTE_COUNTS: u16 = 279;
const TAG_SUB_IFDS: u16 = 330;
const TAG_JPEG_OFFSET: u16 = 513;
const TAG_JPEG_LENGTH: u16 = 514;

const TYPE_SHORT: u16 = 3;
const TYPE_LONG: u16 = 4;
const TYPE_IFD: u16 = 13;

const PHOTOMETRIC_CFA: u32 = 32803;
const PHOTOMETRIC_LINEAR_RAW: u32 = 34892;

pub fn decode_raw(path: &Path) -> Result<Pixels, PreviewError> {
    let io_err = |source| PreviewError::Io {
        path: path.to_path_buf(),
        source,
    };
    let malformed = || PreviewError::MalformedContainer {
        path: path.to_path_buf(),
    };
    let too_large = || PreviewError::TooLarge {
        path: path.to_path_buf(),
    };

    let mut source = Source::open(path).map_err(io_err)?;
    let prefix_len = source.len.min(RAF_MAGIC.len() as u64);
    let is_raf = source
        .read_range(0, prefix_len)
        .map_err(io_err)?
        .is_some_and(|prefix| prefix == RAF_MAGIC);

    if is_raf {
        let (offset, length) = raf_jpeg_range(&mut source)
            .map_err(io_err)?
            .ok_or_else(malformed)?;
        let jpeg = match source.read_candidate(offset, length).map_err(io_err)? {
            Range::Data(jpeg) => jpeg,
            Range::OutOfFile => return Err(malformed()),
            Range::TooLarge => return Err(too_large()),
        };
        if !jpeg.starts_with(&JPEG_SOI) {
            return Err(malformed());
        }
        return decode_bytes(path, Cursor::new(jpeg.as_slice()), None);
    }

    let tiff = read_tiff(&mut source)
        .map_err(io_err)?
        .ok_or_else(malformed)?;
    let mut last_error: Option<PreviewError> = None;
    for candidate in &tiff.candidates {
        match try_candidate(path, &mut source, candidate, tiff.orientation) {
            Ok(Some(pixels)) => return Ok(pixels),
            Ok(None) => {}
            Err(error) => last_error = Some(error),
        }
    }
    Err(
        last_error.unwrap_or_else(|| PreviewError::NoEmbeddedPreview {
            path: path.to_path_buf(),
        }),
    )
}

fn try_candidate(
    path: &Path,
    source: &mut Source,
    candidate: &Candidate,
    ifd0_orientation: Option<Orientation>,
) -> Result<Option<Pixels>, PreviewError> {
    let io_err = |source| PreviewError::Io {
        path: path.to_path_buf(),
        source,
    };
    if !source
        .looks_decodable(candidate.offset, candidate.length)
        .map_err(io_err)?
    {
        return Ok(None);
    }
    let jpeg = match source
        .read_candidate(candidate.offset, candidate.length)
        .map_err(io_err)?
    {
        Range::Data(jpeg) => jpeg,
        Range::OutOfFile => return Ok(None),
        Range::TooLarge => {
            return Err(PreviewError::TooLarge {
                path: path.to_path_buf(),
            });
        }
    };
    let fallback = if jpeg_has_exif_orientation(&jpeg) {
        None
    } else {
        ifd0_orientation
    };
    match decode_bytes(path, Cursor::new(jpeg.as_slice()), fallback) {
        Ok(pixels) => Ok(Some(pixels)),
        Err(error @ (PreviewError::Io { .. } | PreviewError::TooLarge { .. })) => Err(error),
        Err(_) => Ok(None),
    }
}

enum Range {
    Data(Vec<u8>),
    OutOfFile,
    TooLarge,
}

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

    fn read_candidate(&mut self, offset: u64, length: u64) -> io::Result<Range> {
        let Some(end) = offset.checked_add(length) else {
            return Ok(Range::OutOfFile);
        };
        if end > self.len {
            return Ok(Range::OutOfFile);
        }
        if length > MAX_JPEG_BYTES {
            return Ok(Range::TooLarge);
        }
        self.file.seek(SeekFrom::Start(offset))?;
        let mut buf = vec![0u8; length as usize];
        self.file.read_exact(&mut buf)?;
        Ok(Range::Data(buf))
    }

    fn read_range(&mut self, offset: u64, length: u64) -> io::Result<Option<Vec<u8>>> {
        Ok(match self.read_candidate(offset, length)? {
            Range::Data(data) => Some(data),
            Range::OutOfFile | Range::TooLarge => None,
        })
    }

    fn looks_decodable(&mut self, offset: u64, length: u64) -> io::Result<bool> {
        let Some(end) = offset.checked_add(length).filter(|&end| end <= self.len) else {
            return Ok(false);
        };
        match self.read_range(offset, 2)? {
            Some(soi) if soi == JPEG_SOI => {}
            _ => return Ok(false),
        }
        let mut pos = offset + 2;
        for _ in 0..MAX_MARKER_HOPS {
            if pos + 4 > end {
                return Ok(false);
            }
            let Some(head) = self.read_range(pos, 4)? else {
                return Ok(false);
            };
            if head[0] != 0xFF {
                return Ok(false);
            }
            let marker = head[1];
            match marker {
                0xFF => pos += 1,
                0x01 | 0xD0..=0xD8 => pos += 2,
                0xC0..=0xC2 => return Ok(true),
                0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return Ok(false),
                0xDA | 0xD9 => return Ok(false),
                _ => {
                    let seg_len = u64::from(u16::from_be_bytes([head[2], head[3]]));
                    if seg_len < 2 {
                        return Ok(false);
                    }
                    pos += 2 + seg_len;
                }
            }
        }
        Ok(false)
    }
}

fn jpeg_has_exif_orientation(jpeg: &[u8]) -> bool {
    let mut pos = 2usize;
    while let Some(head) = jpeg.get(pos..pos + 4) {
        if head[0] != 0xFF {
            return false;
        }
        match head[1] {
            0xFF => pos += 1,
            0x01 | 0xD0..=0xD8 => pos += 2,
            0xDA | 0xD9 => return false,
            marker => {
                let seg_len = usize::from(u16::from_be_bytes([head[2], head[3]]));
                if seg_len < 2 {
                    return false;
                }
                let Some(payload) = jpeg.get(pos + 4..pos + 2 + seg_len) else {
                    return false;
                };
                if marker == 0xE1
                    && let Some(tiff) = payload.strip_prefix(EXIF_PREFIX)
                    && tiff_ifd0_has_orientation(tiff)
                {
                    return true;
                }
                pos += 2 + seg_len;
            }
        }
    }
    false
}

fn tiff_ifd0_has_orientation(tiff: &[u8]) -> bool {
    let Some(endian) = tiff.get(..4).and_then(Endian::from_magic) else {
        return false;
    };
    let Some(offset_bytes) = tiff.get(4..8) else {
        return false;
    };
    let ifd0 = endian.u32([
        offset_bytes[0],
        offset_bytes[1],
        offset_bytes[2],
        offset_bytes[3],
    ]) as usize;
    let Some(count) = ifd0
        .checked_add(IFD_COUNT_LEN)
        .and_then(|end| tiff.get(ifd0..end))
    else {
        return false;
    };
    let count = usize::from(endian.u16([count[0], count[1]]));
    (0..count).any(|i| {
        let at = ifd0 + IFD_COUNT_LEN + i * IFD_ENTRY_LEN;
        tiff.get(at..at.saturating_add(2))
            .is_some_and(|t| endian.u16([t[0], t[1]]) == TAG_ORIENTATION)
    })
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Candidate {
    offset: u64,
    length: u64,
}

struct TiffInfo {
    candidates: Vec<Candidate>,
    orientation: Option<Orientation>,
}

#[derive(Clone, Copy)]
enum Endian {
    Little,
    Big,
}

impl Endian {
    fn from_magic(magic: &[u8]) -> Option<Self> {
        if magic == TIFF_LITTLE_ENDIAN {
            Some(Self::Little)
        } else if magic == TIFF_BIG_ENDIAN {
            Some(Self::Big)
        } else {
            None
        }
    }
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

struct Entry {
    tag: u16,
    kind: u16,
    count: u32,
    field: [u8; 4],
}

struct Ifd {
    entries: Vec<Entry>,
    next: u32,
}

fn read_tiff(source: &mut Source) -> io::Result<Option<TiffInfo>> {
    let Some(header) = source.read_range(0, TIFF_HEADER_LEN as u64)? else {
        return Ok(None);
    };
    let Some(endian) = Endian::from_magic(&header[..4]) else {
        return Ok(None);
    };
    let ifd0 = u64::from(endian.u32([header[4], header[5], header[6], header[7]]));

    let mut candidates: Vec<Candidate> = Vec::new();
    let mut orientation = None;
    let mut visited: HashSet<u64> = HashSet::new();
    let mut pending = vec![(ifd0, 0u32)];
    let mut first = true;

    while let Some((offset, depth)) = pending.pop() {
        if visited.len() >= MAX_IFDS || !visited.insert(offset) {
            continue;
        }
        let Some(ifd) = read_ifd(source, endian, offset)? else {
            first = false;
            continue;
        };

        let mut compression = None;
        let mut photometric = None;
        let (mut jpeg_offset, mut jpeg_length) = (None, None);
        let (mut strip_offsets, mut strip_counts) = (Vec::new(), Vec::new());
        for entry in &ifd.entries {
            match entry.tag {
                TAG_COMPRESSION => compression = first_value(source, endian, entry)?,
                TAG_PHOTOMETRIC => photometric = first_value(source, endian, entry)?,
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

        let is_raw_raster = matches!(photometric, Some(PHOTOMETRIC_CFA | PHOTOMETRIC_LINEAR_RAW));
        if is_raw_raster {
            if ifd.next != 0 {
                pending.push((u64::from(ifd.next), depth));
            }
            continue;
        }
        if let (Some(o), Some(l)) = (jpeg_offset, jpeg_length) {
            candidates.push(Candidate {
                offset: u64::from(o),
                length: u64::from(l),
            });
        }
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

fn read_ifd(source: &mut Source, endian: Endian, offset: u64) -> io::Result<Option<Ifd>> {
    let Some(count_bytes) = source.read_range(offset, 2)? else {
        return Ok(None);
    };
    let count = u64::from(endian.u16([count_bytes[0], count_bytes[1]]));
    let Some(body) = source.read_range(
        offset + IFD_COUNT_LEN as u64,
        count * IFD_ENTRY_LEN as u64 + IFD_NEXT_LEN as u64,
    )?
    else {
        return Ok(None);
    };
    let entries = body[..(count as usize) * IFD_ENTRY_LEN]
        .as_chunks::<IFD_ENTRY_LEN>()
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

fn values(source: &mut Source, endian: Endian, entry: &Entry) -> io::Result<Vec<u32>> {
    let size: u64 = match entry.kind {
        TYPE_SHORT => 2,
        TYPE_LONG | TYPE_IFD => 4,
        _ => return Ok(Vec::new()),
    };
    if entry.count == 0 || entry.count > MAX_VALUES {
        return Ok(Vec::new());
    }
    let total = size * u64::from(entry.count);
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

    const FIRST_IFD_AT: u32 = TIFF_HEADER_LEN as u32;
    const ENTRY_VALUE_AT: usize = 8;
    const JPEG_APP1: [u8; 2] = [0xFF, 0xE1];

    fn header(big: bool) -> Vec<u8> {
        let mut out = if big {
            TIFF_BIG_ENDIAN.to_vec()
        } else {
            TIFF_LITTLE_ENDIAN.to_vec()
        };
        out.extend_from_slice(&put32(big, FIRST_IFD_AT));
        out
    }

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
        (IFD_COUNT_LEN + entries * IFD_ENTRY_LEN + IFD_NEXT_LEN) as u32
    }

    fn dng_interchange(big: bool, jpeg: &[u8], orientation: Option<u16>) -> Vec<u8> {
        let mut entries = vec![];
        if let Some(o) = orientation {
            entries.push((TAG_ORIENTATION, TYPE_SHORT, 1, u32::from(o)));
        }
        let data_at = FIRST_IFD_AT + ifd_len(entries.len() + 2);
        entries.push((TAG_JPEG_OFFSET, TYPE_LONG, 1, data_at));
        entries.push((TAG_JPEG_LENGTH, TYPE_LONG, 1, jpeg.len() as u32));
        let mut out = header(big);
        out.extend(ifd(big, &entries, 0));
        out.extend_from_slice(jpeg);
        out
    }

    fn dng_strip(big: bool, jpeg: &[u8], compression: u16) -> Vec<u8> {
        let data_at = FIRST_IFD_AT + ifd_len(3);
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

    fn dng_subifd(big: bool, raster: &[u8], preview: &[u8]) -> Vec<u8> {
        let ifd0_len = ifd_len(4);
        let sub_at = FIRST_IFD_AT + ifd0_len;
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
        let mut raster = JPEG_SOI.to_vec();
        raster.extend(std::iter::repeat_n(0x55, 5000));
        for big in [false, true] {
            let path = write(dir.path(), "a.dng", &dng_subifd(big, &raster, &jpeg(6, 3)));
            assert_eq!(size(&path), (6, 3));
        }
    }

    #[test]
    fn dng_largest_candidate_wins() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (small, large) = (jpeg(4, 4), jpeg(32, 32));
        let data_at = FIRST_IFD_AT + ifd_len(5);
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
        let mut bytes = header(false);
        bytes.extend(ifd(
            false,
            &[(TAG_COMPRESSION, TYPE_SHORT, 1, 1)],
            FIRST_IFD_AT,
        ));
        let path = write(dir.path(), "a.dng", &bytes);
        assert!(matches!(
            decode(&path),
            Err(PreviewError::NoEmbeddedPreview { .. })
        ));
        let mut bytes = header(true);
        bytes.extend(ifd(true, &[(TAG_SUB_IFDS, TYPE_LONG, 1, FIRST_IFD_AT)], 0));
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

    fn jpeg_with_orientation(width: u32, height: u32, orientation: u16) -> Vec<u8> {
        let plain = jpeg(width, height);
        let mut tiff = TIFF_LITTLE_ENDIAN.to_vec();
        tiff.extend_from_slice(&8u32.to_le_bytes());
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&TAG_ORIENTATION.to_le_bytes());
        tiff.extend_from_slice(&TYPE_SHORT.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&orientation.to_le_bytes());
        tiff.extend_from_slice(&[0, 0]);
        tiff.extend_from_slice(&0u32.to_le_bytes());
        let mut payload = EXIF_PREFIX.to_vec();
        payload.extend_from_slice(&tiff);
        let mut out = plain[..2].to_vec();
        out.extend_from_slice(&JPEG_APP1);
        out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&payload);
        out.extend_from_slice(&plain[2..]);
        out
    }

    #[test]
    fn jpeg_own_orientation_wins_over_ifd0() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = write(
            dir.path(),
            "a.dng",
            &dng_interchange(false, &jpeg_with_orientation(10, 4, 1), Some(6)),
        );
        assert_eq!(size(&path), (10, 4));
        let path = write(
            dir.path(),
            "b.dng",
            &dng_interchange(true, &jpeg_with_orientation(10, 4, 6), Some(6)),
        );
        assert_eq!(size(&path), (4, 10));
    }

    #[test]
    fn raw_raster_photometric_is_never_a_preview() {
        let dir = tempfile::tempdir().expect("tempdir");
        for photometric in [PHOTOMETRIC_CFA, PHOTOMETRIC_LINEAR_RAW] {
            let j = jpeg(8, 6);
            let data_at = FIRST_IFD_AT + ifd_len(4);
            let entries = [
                (TAG_COMPRESSION, TYPE_SHORT, 1, 7),
                (TAG_PHOTOMETRIC, TYPE_SHORT, 1, photometric),
                (TAG_STRIP_OFFSETS, TYPE_LONG, 1, data_at),
                (TAG_STRIP_BYTE_COUNTS, TYPE_LONG, 1, j.len() as u32),
            ];
            let mut bytes = header(false);
            bytes.extend(ifd(false, &entries, 0));
            bytes.extend_from_slice(&j);
            let path = write(dir.path(), "a.dng", &bytes);
            assert!(matches!(
                decode(&path),
                Err(PreviewError::NoEmbeddedPreview { .. })
            ));
        }
    }

    #[test]
    fn subifd_list_of_type_ifd_is_followed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let j = jpeg(9, 5);
        let sub_at = FIRST_IFD_AT + ifd_len(1);
        let data_at = sub_at + ifd_len(2);
        let mut bytes = header(false);
        bytes.extend(ifd(false, &[(TAG_SUB_IFDS, TYPE_IFD, 1, sub_at)], 0));
        bytes.extend(ifd(
            false,
            &[
                (TAG_JPEG_OFFSET, TYPE_LONG, 1, data_at),
                (TAG_JPEG_LENGTH, TYPE_LONG, 1, j.len() as u32),
            ],
            0,
        ));
        bytes.extend_from_slice(&j);
        let path = write(dir.path(), "a.dng", &bytes);
        assert_eq!(size(&path), (9, 5));
    }

    #[test]
    fn container_kind_is_sniffed_not_taken_from_the_extension() {
        let dir = tempfile::tempdir().expect("tempdir");
        let j = jpeg(8, 6);
        let path = write(dir.path(), "a.dng", &raf(&j, 160, j.len() as u32));
        assert_eq!(size(&path), (8, 6));
        let path = write(dir.path(), "b.raf", &dng_interchange(true, &j, None));
        assert_eq!(size(&path), (8, 6));
    }

    #[test]
    fn oversized_in_bounds_range_is_too_large() {
        let dir = tempfile::tempdir().expect("tempdir");
        let j = jpeg(8, 6);
        let big = (MAX_JPEG_BYTES + 1) as u32;

        let mut bytes = raf(&j, 160, big);
        let path = dir.path().join("a.raf");
        std::fs::write(&path, &bytes).expect("write");
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_len(160 + u64::from(big)))
            .expect("extend");
        assert!(matches!(decode(&path), Err(PreviewError::TooLarge { .. })));

        bytes = dng_interchange(false, &j, None);
        let len_field = TIFF_HEADER_LEN + IFD_COUNT_LEN + IFD_ENTRY_LEN + ENTRY_VALUE_AT;
        bytes[len_field..len_field + 4].copy_from_slice(&big.to_le_bytes());
        let path = dir.path().join("a.dng");
        std::fs::write(&path, &bytes).expect("write");
        let total = u64::from(FIRST_IFD_AT) + u64::from(ifd_len(2)) + u64::from(big);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_len(total))
            .expect("extend");
        assert!(matches!(decode(&path), Err(PreviewError::TooLarge { .. })));
    }

    fn looks_decodable(bytes: &[u8]) -> bool {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = write(dir.path(), "x.bin", bytes);
        let mut source = Source::open(&path).expect("open");
        source.looks_decodable(0, bytes.len() as u64).expect("peek")
    }

    #[test]
    fn marker_peek_accepts_baseline_and_progressive_after_big_app_segments() {
        assert!(looks_decodable(&jpeg(8, 8)));
        let mut with_app = vec![0xFF, 0xD8, 0xFF, 0xE1, 0xFF, 0xFF];
        with_app.extend(std::iter::repeat_n(0u8, 0xFFFF - 2));
        with_app.extend_from_slice(&[0xFF, 0xC2, 0, 8, 8, 0, 8, 0, 8, 1]);
        assert!(looks_decodable(&with_app));
    }

    #[test]
    fn marker_peek_rejects_lossless_and_other_unsupported_frames() {
        for sof in [0xC3u8, 0xC5, 0xC9, 0xCA, 0xCF] {
            let bytes = [0xFF, 0xD8, 0xFF, sof, 0, 8, 8, 0, 8, 0, 8, 1];
            assert!(!looks_decodable(&bytes), "SOF {sof:#x}");
        }
        assert!(!looks_decodable(&[0x00, 0x01, 0x02, 0x03]));
        assert!(!looks_decodable(&[0xFF, 0xD8, 0xFF, 0xDA, 0, 2]));
        assert!(!looks_decodable(&[0xFF, 0xD8, 0xFF, 0xE0]));
    }
}
