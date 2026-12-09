//! Errors raised while reading a folder. A scan collects these and keeps going.

use std::io;
use std::path::PathBuf;

/// One problem met during a scan. The scan skips the item and continues.
#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    /// A folder could not be opened or listed (permission denied, removed, not a folder).
    #[error("cannot read folder {path}: {source}")]
    ReadDir {
        /// The folder that could not be read.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: io::Error,
    },
    /// The metadata of one entry could not be read (permission denied, or it vanished).
    #[error("cannot read {path}: {source}")]
    Metadata {
        /// The entry that could not be read.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: io::Error,
    },
}

/// Errors raised while reading the metadata of a file.
/// A file with no EXIF, or contents we cannot parse, is not an error: its fields are just empty.
#[derive(Debug, thiserror::Error)]
pub enum MetadataError {
    /// The file could not be opened or read (missing, permission denied, or it vanished).
    #[error("cannot read {path}: {source}")]
    Io {
        /// The file that could not be read.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: io::Error,
    },
}

/// Errors raised while making a preview of a file.
#[derive(Debug, thiserror::Error)]
pub enum PreviewError {
    /// The file could not be read (missing, permission denied, or it vanished).
    #[error("cannot read {path}: {source}")]
    Io {
        /// The file that could not be read.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: io::Error,
    },
    /// The file's extension has no preview decoder.
    #[error("no preview for {path}")]
    Unsupported {
        /// The file that has no decoder.
        path: PathBuf,
    },
    /// The file has a supported extension but its contents could not be decoded.
    #[error("cannot decode {path}: {source}")]
    Decode {
        /// The file that could not be decoded.
        path: PathBuf,
        /// The decoder's error.
        #[source]
        source: image::ImageError,
    },
    /// The image is larger than the decoder's limits allow.
    #[error("{path} is too large to preview")]
    TooLarge {
        /// The image that exceeds the limits.
        path: PathBuf,
    },
    /// A RAW file is well-formed enough to open but holds no embedded JPEG that decodes.
    #[error("{path} has no embedded preview")]
    NoEmbeddedPreview {
        /// The RAW file without a usable preview.
        path: PathBuf,
    },
    /// A RAW file's container is damaged: wrong header, or offsets outside the file.
    #[error("{path} is not a valid RAW container")]
    MalformedContainer {
        /// The file whose container could not be understood.
        path: PathBuf,
    },
}
