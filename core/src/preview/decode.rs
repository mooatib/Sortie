use std::fs::File;
use std::io::{BufRead, BufReader, Seek};
use std::path::Path;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageReader, Limits};

use crate::error::PreviewError;

const MAX_SIDE: u32 = 20_000;

const MAX_ALLOC: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn decode(path: &Path) -> Result<Pixels, PreviewError> {
    match extension_lowercase(path).as_deref() {
        Some("jpg" | "jpeg" | "png") => {
            let file = File::open(path).map_err(|source| PreviewError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            decode_bytes(path, BufReader::new(file), None)
        }
        Some("dng" | "raf") => super::raw::decode_raw(path),
        _ => Err(PreviewError::Unsupported {
            path: path.to_path_buf(),
        }),
    }
}

pub(super) fn decode_bytes<R: BufRead + Seek>(
    path: &Path,
    reader: R,
    fallback_orientation: Option<Orientation>,
) -> Result<Pixels, PreviewError> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);

    let mut reader = ImageReader::new(reader)
        .with_guessed_format()
        .map_err(|source| PreviewError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    reader.limits(limits);

    let mut decoder = reader
        .into_decoder()
        .map_err(|source| map_image_error(path, source))?;
    let mut orientation = decoder
        .orientation()
        .map_err(|source| map_image_error(path, source))?;
    if orientation == Orientation::NoTransforms
        && let Some(fallback) = fallback_orientation
    {
        orientation = fallback;
    }
    let mut image =
        DynamicImage::from_decoder(decoder).map_err(|source| map_image_error(path, source))?;
    image.apply_orientation(orientation);

    let (width, height) = (image.width(), image.height());
    Ok(Pixels {
        width,
        height,
        rgba: image.into_rgba8().into_raw(),
    })
}

fn extension_lowercase(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
}

pub fn is_supported(path: &Path) -> bool {
    matches!(
        extension_lowercase(path).as_deref(),
        Some("jpg" | "jpeg" | "png" | "dng" | "raf")
    )
}

fn map_image_error(path: &Path, error: ImageError) -> PreviewError {
    match error {
        ImageError::IoError(source) => PreviewError::Io {
            path: path.to_path_buf(),
            source,
        },
        ImageError::Limits(_) => PreviewError::TooLarge {
            path: path.to_path_buf(),
        },
        source => PreviewError::Decode {
            path: path.to_path_buf(),
            source,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayImage, ImageEncoder, Luma, Rgba, RgbaImage};

    const EXIF_PREFIX: &[u8; 6] = b"Exif\0\0";
    const TIFF_LITTLE_ENDIAN: &[u8; 4] = b"II*\0";
    const JPEG_APP1: [u8; 2] = [0xFF, 0xE1];
    const TAG_ORIENTATION: u16 = 0x0112;
    const TYPE_SHORT: u16 = 3;
    const FIRST_IFD_AT: u32 = 8;

    fn write_png(dir: &Path, name: &str, width: u32, height: u32) -> std::path::PathBuf {
        let path = dir.join(name);
        RgbaImage::from_pixel(width, height, Rgba([200, 30, 30, 255]))
            .save(&path)
            .expect("write png fixture");
        path
    }

    fn jpeg_with_orientation(width: u32, height: u32, orientation: u16) -> Vec<u8> {
        let mut plain = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut plain)
            .write_image(
                &vec![128u8; (width * height * 3) as usize],
                width,
                height,
                image::ExtendedColorType::Rgb8,
            )
            .expect("encode jpeg fixture");

        let mut tiff = TIFF_LITTLE_ENDIAN.to_vec();
        tiff.extend_from_slice(&FIRST_IFD_AT.to_le_bytes());
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&TAG_ORIENTATION.to_le_bytes());
        tiff.extend_from_slice(&TYPE_SHORT.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&orientation.to_le_bytes());
        tiff.extend_from_slice(&[0, 0]);
        tiff.extend_from_slice(&0u32.to_le_bytes());

        let mut payload = EXIF_PREFIX.to_vec();
        payload.extend_from_slice(&tiff);
        let segment_len = (payload.len() + 2) as u16;

        let mut out = plain[..2].to_vec();
        out.extend_from_slice(&JPEG_APP1);
        out.extend_from_slice(&segment_len.to_be_bytes());
        out.extend_from_slice(&payload);
        out.extend_from_slice(&plain[2..]);
        out
    }

    #[test]
    fn decodes_png_to_rgba() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = write_png(dir.path(), "a.png", 4, 2);
        let pixels = decode(&path).expect("decode png");
        assert_eq!((pixels.width, pixels.height), (4, 2));
        assert_eq!(pixels.rgba.len(), 4 * 2 * 4);
        assert_eq!(&pixels.rgba[0..4], &[200, 30, 30, 255]);
    }

    #[test]
    fn decodes_jpeg_by_extension_in_any_case() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("b.JPG");
        std::fs::write(&path, jpeg_with_orientation(6, 4, 1)).expect("write jpeg");
        let pixels = decode(&path).expect("decode jpeg");
        assert_eq!((pixels.width, pixels.height), (6, 4));
    }

    #[test]
    fn applies_exif_orientation_by_swapping_dimensions() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("rotated.jpg");
        std::fs::write(&path, jpeg_with_orientation(6, 4, 6)).expect("write jpeg");
        let pixels = decode(&path).expect("decode rotated jpeg");
        assert_eq!((pixels.width, pixels.height), (4, 6));
    }

    #[test]
    fn unsupported_extension_is_reported_without_reading() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("notes.txt");
        std::fs::write(&path, b"hello").expect("write text");
        assert!(matches!(
            decode(&path),
            Err(PreviewError::Unsupported { .. })
        ));
    }

    #[test]
    fn missing_file_is_an_io_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("missing.png");
        assert!(matches!(decode(&path), Err(PreviewError::Io { .. })));
    }

    #[test]
    fn garbage_with_image_extension_is_a_decode_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("fake.png");
        std::fs::write(&path, b"this is not a png at all").expect("write garbage");
        assert!(matches!(decode(&path), Err(PreviewError::Decode { .. })));
    }

    #[test]
    fn oversized_image_is_too_large() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("tall.png");
        let tall = GrayImage::from_pixel(1, MAX_SIDE + 1, Luma([0]));
        tall.save(&path).expect("write tall png");
        assert!(matches!(decode(&path), Err(PreviewError::TooLarge { .. })));
    }

    #[test]
    fn every_truncation_of_a_png_fails_without_panicking() {
        let dir = tempfile::tempdir().expect("tempdir");
        let full = write_png(dir.path(), "full.png", 8, 8);
        let bytes = std::fs::read(&full).expect("read fixture");
        let cut = dir.path().join("cut.png");
        for len in 0..bytes.len() - 12 {
            std::fs::write(&cut, &bytes[..len]).expect("write truncated");
            assert!(decode(&cut).is_err(), "decoded a file cut to {len} bytes");
        }
    }
}
