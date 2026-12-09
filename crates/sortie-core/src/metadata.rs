//! Reads what the info panel shows about a file: pixel size, and EXIF for photos.
//! Pure file reading, no GUI. Callers run it on a background executor.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use exif::{Exif, In, Reader, Tag, Value};
use image::ImageReader;

use crate::error::MetadataError;

/// What we know about one file. Every field is optional: most files have only some of them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metadata {
    /// Width and height in pixels, with the EXIF rotation applied (so portrait photos are tall).
    pub dimensions: Option<(u32, u32)>,
    /// Camera maker and model, joined with a space.
    pub camera: Option<String>,
    /// Lens model.
    pub lens: Option<String>,
    /// Exposure time as the camera wrote it, e.g. `1/250 s`.
    pub exposure: Option<String>,
    /// Aperture, e.g. `f/2.8`.
    pub f_number: Option<String>,
    /// ISO speed.
    pub iso: Option<u32>,
    /// Focal length, e.g. `35 mm`.
    pub focal_length: Option<String>,
    /// Capture time in EXIF's own text form, `YYYY:MM:DD HH:MM:SS`. It sorts as text.
    pub capture_time: Option<String>,
    /// Latitude and longitude in decimal degrees (negative for south and west).
    pub gps: Option<(f64, f64)>,
}

/// Reads the metadata of `path`. Returns an error only when the file cannot be read at all.
pub fn read_metadata(path: &Path) -> Result<Metadata, MetadataError> {
    let file = File::open(path).map_err(|source| MetadataError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    // No EXIF, or a container the EXIF reader does not know: keep the rest of the metadata.
    let exif = Reader::new()
        .read_from_container(&mut BufReader::new(file))
        .ok();

    let mut metadata = match &exif {
        Some(exif) => from_exif(exif),
        None => Metadata::default(),
    };
    // The pixel size comes from the image header when we can read it; RAW files we cannot
    // decode fall back to the EXIF image size.
    let size = header_size(path).or_else(|| exif.as_ref().and_then(exif_size));
    metadata.dimensions = size.map(|(w, h)| match exif.as_ref().and_then(orientation) {
        Some(5..=8) => (h, w),
        _ => (w, h),
    });
    Ok(metadata)
}

/// Width and height from the image header, without decoding the pixels.
fn header_size(path: &Path) -> Option<(u32, u32)> {
    ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// Width and height from the EXIF image tags, used when the header cannot be read.
fn exif_size(exif: &Exif) -> Option<(u32, u32)> {
    let width = exif
        .get_field(Tag::ImageWidth, In::PRIMARY)?
        .value
        .get_uint(0)?;
    let height = exif
        .get_field(Tag::ImageLength, In::PRIMARY)?
        .value
        .get_uint(0)?;
    Some((width, height))
}

/// The EXIF orientation code (1 to 8), if present.
fn orientation(exif: &Exif) -> Option<u32> {
    exif.get_field(Tag::Orientation, In::PRIMARY)?
        .value
        .get_uint(0)
}

/// Fills the EXIF fields. Missing or blank tags leave the field empty.
fn from_exif(exif: &Exif) -> Metadata {
    Metadata {
        dimensions: None,
        camera: camera_name(exif),
        lens: ascii(exif, Tag::LensModel),
        exposure: shown_with_unit(exif, Tag::ExposureTime),
        f_number: shown(exif, Tag::FNumber).map(|value| format!("f/{value}")),
        iso: exif
            .get_field(Tag::PhotographicSensitivity, In::PRIMARY)
            .and_then(|field| field.value.get_uint(0)),
        focal_length: shown_with_unit(exif, Tag::FocalLength),
        capture_time: ascii(exif, Tag::DateTimeOriginal),
        gps: gps_position(exif),
    }
}

/// The maker and model, without repeating the maker when the model already starts with it.
fn camera_name(exif: &Exif) -> Option<String> {
    let make = ascii(exif, Tag::Make);
    let model = ascii(exif, Tag::Model);
    match (make, model) {
        (Some(make), Some(model)) if model.starts_with(&make) => Some(model),
        (Some(make), Some(model)) => Some(format!("{make} {model}")),
        (make, model) => make.or(model),
    }
}

/// A text tag, trimmed. Blank values count as missing.
fn ascii(exif: &Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let Value::Ascii(parts) = &field.value else {
        return None;
    };
    let first = parts.first()?;
    let text = String::from_utf8_lossy(first).trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// A numeric tag in the form the EXIF reader prints it, e.g. `1/250 s`.
fn shown(exif: &Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let text = field.display_value().to_string().trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// Like `shown`, with the tag's unit added (e.g. `mm`).
fn shown_with_unit(exif: &Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let text = field.display_value().with_unit(exif).to_string();
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// Latitude and longitude from the GPS tags, if both are present.
fn gps_position(exif: &Exif) -> Option<(f64, f64)> {
    let latitude = degrees(exif, Tag::GPSLatitude, Tag::GPSLatitudeRef, "S")?;
    let longitude = degrees(exif, Tag::GPSLongitude, Tag::GPSLongitudeRef, "W")?;
    Some((latitude, longitude))
}

/// Degrees, minutes and seconds (three rationals) as decimal degrees, signed by the reference.
fn degrees(exif: &Exif, value: Tag, reference: Tag, negative: &str) -> Option<f64> {
    let Value::Rational(parts) = &exif.get_field(value, In::PRIMARY)?.value else {
        return None;
    };
    let [deg, min, sec] = parts.as_slice() else {
        return None;
    };
    let decimal = rational(deg)? + rational(min)? / 60.0 + rational(sec)? / 3600.0;
    let is_negative = ascii(exif, reference).is_some_and(|r| r.starts_with(negative));
    Some(if is_negative { -decimal } else { decimal })
}

/// A rational as a float. A zero denominator is treated as missing.
fn rational(value: &exif::Rational) -> Option<f64> {
    (value.denom != 0).then(|| f64::from(value.num) / f64::from(value.denom))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// One IFD entry for the test TIFF builder. `payload` is the raw value bytes.
    struct Entry {
        tag: u16,
        kind: u16,
        count: u32,
        payload: Vec<u8>,
    }

    const ASCII: u16 = 2;
    const SHORT: u16 = 3;
    const LONG: u16 = 4;
    const RATIONAL: u16 = 5;

    fn ascii_entry(tag: u16, text: &str) -> Entry {
        let mut payload = text.as_bytes().to_vec();
        payload.push(0);
        Entry {
            tag,
            kind: ASCII,
            count: payload.len() as u32,
            payload,
        }
    }

    fn short_entry(tag: u16, value: u16) -> Entry {
        Entry {
            tag,
            kind: SHORT,
            count: 1,
            payload: value.to_le_bytes().to_vec(),
        }
    }

    fn rationals_entry(tag: u16, parts: &[(u32, u32)]) -> Entry {
        let payload = parts
            .iter()
            .flat_map(|(n, d)| n.to_le_bytes().into_iter().chain(d.to_le_bytes()))
            .collect();
        Entry {
            tag,
            kind: RATIONAL,
            count: parts.len() as u32,
            payload,
        }
    }

    /// A pointer to a sub-IFD. Its value is filled in once the layout is known.
    fn pointer_entry(tag: u16) -> Entry {
        Entry {
            tag,
            kind: LONG,
            count: 1,
            payload: vec![0; 4],
        }
    }

    /// Size of an IFD table: entry count, 12 bytes per entry, next-IFD offset.
    fn table_size(entries: &[Entry]) -> usize {
        2 + 12 * entries.len() + 4
    }

    /// Writes one IFD table. Payloads longer than 4 bytes go to `data`, after `data_start`.
    fn write_table(entries: &[Entry], data_start: usize, data: &mut Vec<u8>) -> Vec<u8> {
        let mut table = (entries.len() as u16).to_le_bytes().to_vec();
        for entry in entries {
            table.extend(entry.tag.to_le_bytes());
            table.extend(entry.kind.to_le_bytes());
            table.extend(entry.count.to_le_bytes());
            if entry.payload.len() <= 4 {
                let mut inline = entry.payload.clone();
                inline.resize(4, 0);
                table.extend(inline);
            } else {
                let offset = data_start + data.len();
                table.extend((offset as u32).to_le_bytes());
                data.extend(&entry.payload);
                if data.len() % 2 == 1 {
                    data.push(0);
                }
            }
        }
        table.extend(0u32.to_le_bytes());
        table
    }

    /// A little-endian TIFF with IFD0, an Exif IFD and a GPS IFD, in that order.
    /// The pointer entries in `ifd0` are set by this function.
    fn tiff(mut ifd0: Vec<Entry>, exif_ifd: Vec<Entry>, gps_ifd: Vec<Entry>) -> Vec<u8> {
        let exif_start = 8 + table_size(&ifd0);
        let gps_start = exif_start + table_size(&exif_ifd);
        let data_start = gps_start + table_size(&gps_ifd);
        for entry in ifd0.iter_mut() {
            match entry.tag {
                0x8769 => entry.payload = (exif_start as u32).to_le_bytes().to_vec(),
                0x8825 => entry.payload = (gps_start as u32).to_le_bytes().to_vec(),
                _ => {}
            }
        }
        let mut data = Vec::new();
        let mut out = b"II*\0".to_vec();
        out.extend(8u32.to_le_bytes());
        out.extend(write_table(&ifd0, data_start, &mut data));
        out.extend(write_table(&exif_ifd, data_start, &mut data));
        out.extend(write_table(&gps_ifd, data_start, &mut data));
        out.extend(data);
        out
    }

    /// Puts an APP1 EXIF segment right after the JPEG start marker.
    fn insert_exif(jpeg: &[u8], tiff: &[u8]) -> Vec<u8> {
        let mut segment = b"Exif\0\0".to_vec();
        segment.extend(tiff);
        let length = (segment.len() + 2) as u16;
        let mut out = jpeg[..2].to_vec();
        out.extend([0xFF, 0xE1]);
        out.extend(length.to_be_bytes());
        out.extend(segment);
        out.extend(&jpeg[2..]);
        out
    }

    /// A plain 4 by 3 JPEG, optionally with an EXIF block.
    fn jpeg_bytes(exif: Option<&[u8]>) -> Vec<u8> {
        let mut jpeg = Vec::new();
        let image = image::RgbImage::new(4, 3);
        image
            .write_to(
                &mut std::io::Cursor::new(&mut jpeg),
                image::ImageFormat::Jpeg,
            )
            .expect("encoding a test JPEG in memory cannot fail");
        match exif {
            Some(tiff) => insert_exif(&jpeg, tiff),
            None => jpeg,
        }
    }

    /// A camera-style EXIF block: maker, model, lens, exposure, aperture, ISO, focal length,
    /// capture time, orientation and GPS.
    fn camera_tiff(orientation: u16) -> Vec<u8> {
        let ifd0 = vec![
            ascii_entry(0x010F, "FUJIFILM"),
            ascii_entry(0x0110, "FUJIFILM X-T5"),
            short_entry(0x0112, orientation),
            pointer_entry(0x8769),
            pointer_entry(0x8825),
        ];
        let exif_ifd = vec![
            rationals_entry(0x829A, &[(1, 250)]),
            rationals_entry(0x829D, &[(28, 10)]),
            short_entry(0x8827, 400),
            rationals_entry(0x920A, &[(35, 1)]),
            ascii_entry(0x9003, "2026:12:09 14:30:00"),
            ascii_entry(0xA434, "XF35mmF1.4 R"),
        ];
        let gps_ifd = vec![
            ascii_entry(0x0001, "S"),
            rationals_entry(0x0002, &[(33, 1), (52, 1), (0, 1)]),
            ascii_entry(0x0003, "E"),
            rationals_entry(0x0004, &[(151, 1), (12, 1), (30, 1)]),
        ];
        tiff(ifd0, exif_ifd, gps_ifd)
    }

    /// Writes `bytes` into a fresh temporary folder and returns the path.
    fn write_file(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = dir.path().join(name);
        fs::write(&path, bytes).expect("writing a test file in a temporary folder");
        path
    }

    #[test]
    fn reads_camera_exif_and_size() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = write_file(&dir, "a.jpg", &jpeg_bytes(Some(&camera_tiff(1))));

        let meta = read_metadata(&path).expect("readable");

        assert_eq!(meta.dimensions, Some((4, 3)));
        assert_eq!(meta.camera.as_deref(), Some("FUJIFILM X-T5"));
        assert_eq!(meta.lens.as_deref(), Some("XF35mmF1.4 R"));
        assert_eq!(meta.exposure.as_deref(), Some("1/250 s"));
        assert_eq!(meta.f_number.as_deref(), Some("f/2.8"));
        assert_eq!(meta.iso, Some(400));
        assert_eq!(meta.focal_length.as_deref(), Some("35 mm"));
        assert_eq!(meta.capture_time.as_deref(), Some("2026:12:09 14:30:00"));
    }

    #[test]
    fn reads_gps_with_signs_from_references() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = write_file(&dir, "a.jpg", &jpeg_bytes(Some(&camera_tiff(1))));

        let (lat, lon) = read_metadata(&path)
            .expect("readable")
            .gps
            .expect("GPS present");

        assert!((lat - -(33.0 + 52.0 / 60.0)).abs() < 1e-9, "latitude {lat}");
        assert!(
            (lon - (151.0 + 12.0 / 60.0 + 30.0 / 3600.0)).abs() < 1e-9,
            "longitude {lon}"
        );
    }

    #[test]
    fn rotated_orientation_swaps_width_and_height() {
        let dir = tempfile::tempdir().expect("temp dir");
        // Orientation 6 means the camera was turned a quarter turn: the picture is 3 wide, 4 tall.
        let path = write_file(&dir, "a.jpg", &jpeg_bytes(Some(&camera_tiff(6))));

        let meta = read_metadata(&path).expect("readable");

        assert_eq!(meta.dimensions, Some((3, 4)));
    }

    #[test]
    fn jpeg_without_exif_has_size_only() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = write_file(&dir, "plain.jpg", &jpeg_bytes(None));

        let meta = read_metadata(&path).expect("readable");

        assert_eq!(meta.dimensions, Some((4, 3)));
        assert_eq!(meta.camera, None);
        assert_eq!(meta.iso, None);
        assert_eq!(meta.gps, None);
    }

    #[test]
    fn non_image_file_has_no_fields_and_no_error() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = write_file(&dir, "notes.txt", b"not an image at all");

        let meta = read_metadata(&path).expect("readable");

        assert_eq!(meta, Metadata::default());
    }

    #[test]
    fn missing_file_is_an_error() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("gone.jpg");

        let result = read_metadata(&path);

        assert!(matches!(result, Err(MetadataError::Io { .. })));
    }
}
