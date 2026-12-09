//! Makes a thumbnail from a JPEG or PNG file: decode, rotate by EXIF, shrink to fit.

use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageError, ImageReader, Limits};

use super::ThumbnailError;

/// Default longest side of a thumbnail, in pixels.
pub const DEFAULT_MAX_SIDE: u32 = 256;

/// Largest width or height the decoder accepts. Same limit as `preview::decode`.
const MAX_SIDE: u32 = 20_000;

/// Largest number of bytes the decoder may allocate. Same limit as `preview::decode`.
const MAX_ALLOC: u64 = 512 * 1024 * 1024;

/// A small image as plain owned RGBA bytes. Holds no GUI types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes, row by row, red-green-blue-alpha.
    pub rgba: Vec<u8>,
}

/// True for the extensions `generate` handles (case ignored).
pub fn is_supported(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    matches!(ext.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png")
}

/// Decodes `path`, applies its EXIF orientation and shrinks it so neither side exceeds
/// `max_side`, keeping the aspect ratio. A smaller image is never enlarged.
pub fn generate(path: &Path, max_side: u32) -> Result<Thumbnail, ThumbnailError> {
    if !is_supported(path) {
        return Err(ThumbnailError::Unsupported {
            path: path.to_path_buf(),
        });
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
    // The orientation must be read before the decoder is consumed by `from_decoder`.
    let orientation = decoder
        .orientation()
        .map_err(|source| map_image_error(path, source))?;
    let mut image =
        DynamicImage::from_decoder(decoder).map_err(|source| map_image_error(path, source))?;
    image.apply_orientation(orientation);

    if image.width() > max_side || image.height() > max_side {
        // `thumbnail` keeps the aspect ratio and fits inside the box; it is much faster
        // than `resize` with a high-quality filter, which matters for thousands of files.
        image = image.thumbnail(max_side, max_side);
    }
    let (width, height) = (image.width(), image.height());
    Ok(Thumbnail {
        width,
        height,
        rgba: image.into_rgba8().into_raw(),
    })
}

/// Turns a decoder error into a `ThumbnailError`.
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

    /// A JPEG with an EXIF Orientation tag, built by splicing an APP1 segment after SOI.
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
        // Orientation 6 means rotate 90 degrees: a 64x32 file shows as 32x64.
        std::fs::write(&path, jpeg_with_orientation(64, 32, 6)).expect("write");
        let thumb = generate(&path, 256).expect("generate");
        assert_eq!((thumb.width, thumb.height), (32, 64));
    }

    #[test]
    fn unsupported_extension_is_reported() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("shot.raf");
        std::fs::write(&path, b"not an image").expect("write");
        assert!(matches!(
            generate(&path, 256),
            Err(ThumbnailError::Unsupported { .. })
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
