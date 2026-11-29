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
