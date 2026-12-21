use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageError, ImageReader, Limits, RgbaImage};

use super::ThumbnailError;
use crate::error::PreviewError;
use crate::preview;

pub const DEFAULT_MAX_SIDE: u32 = 256;

const MAX_SIDE: u32 = 20_000;

const MAX_ALLOC: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn extension_lowercase(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
}

fn is_raw(path: &Path) -> bool {
    matches!(extension_lowercase(path).as_deref(), Some("dng" | "raf"))
}

pub fn is_supported(path: &Path) -> bool {
    matches!(
        extension_lowercase(path).as_deref(),
        Some("jpg" | "jpeg" | "png" | "dng" | "raf")
    )
}

fn generate_raw(path: &Path, max_side: u32) -> Result<Thumbnail, ThumbnailError> {
    let pixels = preview::decode(path).map_err(|error| map_preview_error(path, error))?;
    let too_large = || ThumbnailError::TooLarge {
        path: path.to_path_buf(),
    };
    let rgba =
        RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba).ok_or_else(too_large)?;
    let mut image = DynamicImage::ImageRgba8(rgba);
    if image.width() > max_side || image.height() > max_side {
        image = image.thumbnail(max_side, max_side);
    }
    let (width, height) = (image.width(), image.height());
    Ok(Thumbnail {
        width,
        height,
        rgba: image.into_rgba8().into_raw(),
    })
}

fn map_preview_error(path: &Path, error: PreviewError) -> ThumbnailError {
    match error {
        PreviewError::Io { source, .. } => ThumbnailError::Io {
            path: path.to_path_buf(),
            source,
        },
        PreviewError::TooLarge { .. } => ThumbnailError::TooLarge {
            path: path.to_path_buf(),
        },
        PreviewError::Decode { source, .. } => ThumbnailError::Decode {
            path: path.to_path_buf(),
            source,
        },
        PreviewError::Unsupported { .. }
        | PreviewError::NoEmbeddedPreview { .. }
        | PreviewError::MalformedContainer { .. } => ThumbnailError::Unsupported {
            path: path.to_path_buf(),
        },
    }
}

pub fn generate(path: &Path, max_side: u32) -> Result<Thumbnail, ThumbnailError> {
    if !is_supported(path) {
        return Err(ThumbnailError::Unsupported {
            path: path.to_path_buf(),
        });
    }

    if is_raw(path) {
        return generate_raw(path, max_side);
    }

    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);

    let mut reader = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|source| ThumbnailError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    reader.limits(limits);

    let mut decoder = reader
        .into_decoder()
        .map_err(|source| map_image_error(path, source))?;
    let orientation = decoder
        .orientation()
        .map_err(|source| map_image_error(path, source))?;
    let mut image =
        DynamicImage::from_decoder(decoder).map_err(|source| map_image_error(path, source))?;
    image.apply_orientation(orientation);

    if image.width() > max_side || image.height() > max_side {
        image = image.thumbnail(max_side, max_side);
    }
    let (width, height) = (image.width(), image.height());
    Ok(Thumbnail {
        width,
        height,
        rgba: image.into_rgba8().into_raw(),
    })
}

fn map_image_error(path: &Path, error: ImageError) -> ThumbnailError {
    match error {
        ImageError::IoError(source) => ThumbnailError::Io {
            path: path.to_path_buf(),
            source,
        },
        ImageError::Limits(_) => ThumbnailError::TooLarge {
            path: path.to_path_buf(),
        },
        source => ThumbnailError::Decode {
            path: path.to_path_buf(),
            source,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageEncoder, Rgba, RgbaImage};
    use std::path::PathBuf;

    fn write_png(dir: &Path, name: &str, width: u32, height: u32) -> PathBuf {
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
        let mut tiff = b"II*\0".to_vec();
        tiff.extend_from_slice(&8u32.to_le_bytes());
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x0112u16.to_le_bytes());
        tiff.extend_from_slice(&3u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&orientation.to_le_bytes());
        tiff.extend_from_slice(&[0, 0]);
        tiff.extend_from_slice(&0u32.to_le_bytes());
        let mut payload = b"Exif\0\0".to_vec();
        payload.extend_from_slice(&tiff);
        let segment_len = (payload.len() + 2) as u16;
        let mut out = plain[..2].to_vec();
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&segment_len.to_be_bytes());
        out.extend_from_slice(&payload);
        out.extend_from_slice(&plain[2..]);
        out
    }

    #[test]
    fn fits_max_side_keeping_aspect() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = write_png(dir.path(), "wide.png", 1000, 500);
        let thumb = generate(&path, 256).expect("generate");
        assert_eq!((thumb.width, thumb.height), (256, 128));
        assert_eq!(thumb.rgba.len(), 256 * 128 * 4);
    }

    #[test]
    fn small_image_is_not_upscaled() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = write_png(dir.path(), "small.png", 40, 30);
        let thumb = generate(&path, 256).expect("generate");
        assert_eq!((thumb.width, thumb.height), (40, 30));
    }

    #[test]
    fn orientation_is_applied() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("rotated.jpg");
        std::fs::write(&path, jpeg_with_orientation(64, 32, 6)).expect("write");
        let thumb = generate(&path, 256).expect("generate");
        assert_eq!((thumb.width, thumb.height), (32, 64));
    }

    #[test]
    fn unsupported_extension_is_reported() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("shot.cr3");
        std::fs::write(&path, b"not an image").expect("write");
        assert!(!is_supported(&path));
        assert!(matches!(
            generate(&path, 256),
            Err(ThumbnailError::Unsupported { .. })
        ));
    }

    fn raf_with_jpeg(jpeg: &[u8]) -> Vec<u8> {
        let offset = 160u32;
        let mut out = b"FUJIFILMCCD-RAW ".to_vec();
        out.resize(84, 0);
        out.extend_from_slice(&offset.to_be_bytes());
        out.extend_from_slice(&(jpeg.len() as u32).to_be_bytes());
        out.resize(offset as usize, 0);
        out.extend_from_slice(jpeg);
        out
    }

    #[test]
    fn raf_thumbnail_comes_from_the_embedded_preview() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("shot.raf");
        std::fs::write(&path, raf_with_jpeg(&jpeg_with_orientation(1000, 500, 1))).expect("write");
        assert!(is_supported(&path));
        let thumb = generate(&path, 256).expect("generate");
        assert_eq!((thumb.width, thumb.height), (256, 128));
        assert_eq!(thumb.rgba.len(), 256 * 128 * 4);
    }

    #[test]
    fn raf_thumbnail_applies_preview_orientation() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("rot.RAF");
        std::fs::write(&path, raf_with_jpeg(&jpeg_with_orientation(64, 32, 6))).expect("write");
        let thumb = generate(&path, 256).expect("generate");
        assert_eq!((thumb.width, thumb.height), (32, 64));
    }

    #[test]
    fn raw_without_a_preview_is_unsupported() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("empty.dng");
        std::fs::write(&path, b"not a raw file").expect("write");
        assert!(matches!(
            generate(&path, 256),
            Err(ThumbnailError::Unsupported { .. })
        ));
    }

    #[test]
    fn missing_raw_file_is_io() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("gone.dng");
        assert!(matches!(
            generate(&path, 256),
            Err(ThumbnailError::Io { .. })
        ));
    }

    #[test]
    fn corrupt_file_is_a_decode_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("bad.jpg");
        std::fs::write(&path, b"definitely not a jpeg").expect("write");
        assert!(generate(&path, 256).is_err());
        assert!(!matches!(
            generate(&path, 256),
            Err(ThumbnailError::Unsupported { .. })
        ));
    }

    #[test]
    fn missing_file_is_io() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("gone.png");
        assert!(matches!(
            generate(&path, 256),
            Err(ThumbnailError::Io { .. })
        ));
    }
}
