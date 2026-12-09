//! Decodes JPEG, PNG and (through their embedded JPEG) DNG and RAF files to RGBA pixels.

use std::fs::File;
use std::io::{BufRead, BufReader, Seek};
use std::path::Path;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageReader, Limits};

use crate::error::PreviewError;

/// Largest width or height the decoder accepts, in pixels.
const MAX_SIDE: u32 = 20_000;

/// Largest number of bytes the decoder may allocate for one image.
const MAX_ALLOC: u64 = 512 * 1024 * 1024;

/// A decoded image as plain owned RGBA bytes. Holds no GUI types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pixels {
    /// Width in pixels, after orientation is applied.
    pub width: u32,
    /// Height in pixels, after orientation is applied.
    pub height: u32,
    /// `width * height * 4` bytes, row by row, red-green-blue-alpha.
    pub rgba: Vec<u8>,
}

/// Decodes a JPEG, PNG, DNG or Fuji RAF file. Other extensions give
/// `PreviewError::Unsupported`. RAW files are shown through their embedded JPEG.
pub fn decode(path: &Path) -> Result<Pixels, PreviewError> {
    match extension_lowercase(path).as_deref() {
        Some("jpg" | "jpeg" | "png") => {
            // Stream from the file instead of reading it whole; `BufReader` supplies the
            // `BufRead + Seek` the image reader needs.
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

/// Decodes JPEG or PNG data (format guessed from the content) into RGBA pixels.
///
/// `path` is only used to label errors. The EXIF orientation inside the image is applied;
/// when the decoder reports no transform, `fallback_orientation` is used instead. (The
/// decoder cannot tell a missing tag from "normal"; the RAW caller therefore passes the
/// fallback only for JPEGs it has checked carry no Orientation tag.)
/// `reader` is taken by value and consumed: the decoder streams from it.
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
    // The orientation must be read before the decoder is consumed by `from_decoder`.
    let mut orientation = decoder
        .orientation()
        .map_err(|source| map_image_error(path, source))?;
    // A "normal" result defers to the caller's fallback (see the function docs).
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

/// True for the extensions this decoder handles (case ignored).
pub fn is_supported(path: &Path) -> bool {
    matches!(
        extension_lowercase(path).as_deref(),
        Some("jpg" | "jpeg" | "png" | "dng" | "raf")
    )
}

/// Turns a decoder error into a `PreviewError`. A file with a supported extension that
/// cannot be decoded is `Decode`, so `Unsupported` only ever means the extension.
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

    /// A PNG file of `width` by `height` pixels, written with image's own encoder.
    fn write_png(dir: &Path, name: &str, width: u32, height: u32) -> std::path::PathBuf {
        let path = dir.join(name);
        RgbaImage::from_pixel(width, height, Rgba([200, 30, 30, 255]))
            .save(&path)
            .expect("write png fixture");
        path
    }

    /// A JPEG of `width` by `height` pixels with an EXIF Orientation tag of `orientation`.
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

        // A little-endian TIFF block with one IFD entry: tag 0x0112 (Orientation).
        let mut tiff = b"II*\0".to_vec();
        tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 starts at byte 8
        tiff.extend_from_slice(&1u16.to_le_bytes()); // one entry
        tiff.extend_from_slice(&0x0112u16.to_le_bytes());
        tiff.extend_from_slice(&3u16.to_le_bytes()); // type SHORT
        tiff.extend_from_slice(&1u32.to_le_bytes()); // one value
        tiff.extend_from_slice(&orientation.to_le_bytes());
        tiff.extend_from_slice(&[0, 0]); // value padding
        tiff.extend_from_slice(&0u32.to_le_bytes()); // no next IFD

        let mut payload = b"Exif\0\0".to_vec();
        payload.extend_from_slice(&tiff);
        let segment_len = (payload.len() + 2) as u16;

        // Insert the APP1 segment right after the SOI marker (FF D8).
        let mut out = plain[..2].to_vec();
        out.extend_from_slice(&[0xFF, 0xE1]);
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
        // Orientation 6 means "rotate 90 degrees clockwise to display".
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
        // One pixel wide and taller than MAX_SIDE: the header alone exceeds the limit.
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
        // The last 12 bytes are the empty IEND chunk. Cutting only those still leaves the
        // full picture, so the loop stops before them.
        for len in 0..bytes.len() - 12 {
            std::fs::write(&cut, &bytes[..len]).expect("write truncated");
            assert!(decode(&cut).is_err(), "decoded a file cut to {len} bytes");
        }
    }
}
