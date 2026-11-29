//! One file found by a scan, with the metadata the list shows.

use std::borrow::Cow;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Broad file category, derived from the extension. Used for the type column and sorting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileKind {
    /// Common raster images (JPEG, PNG, ...).
    Image,
    /// Camera RAW files.
    Raw,
    /// Video files.
    Video,
    /// Anything else.
    Other,
}

impl FileKind {
    /// Classifies a path by its extension, ignoring case.
    pub fn from_path(path: &Path) -> Self {
        let ext = match path.extension() {
            Some(ext) => ext.to_string_lossy().to_ascii_lowercase(),
            None => return Self::Other,
        };
        match ext.as_str() {
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "tif" | "tiff" | "bmp" | "heic" => {
                Self::Image
            }
            "raf" | "dng" | "cr2" | "cr3" | "nef" | "arw" | "orf" | "rw2" | "pef" | "srw" => {
                Self::Raw
            }
            "mp4" | "mov" | "m4v" | "avi" | "mkv" => Self::Video,
            _ => Self::Other,
        }
    }

    /// Short label for the type column.
    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Raw => "RAW",
            Self::Video => "Video",
            Self::Other => "Other",
        }
    }
}

/// A regular file found by a scan. Paths stay as `PathBuf` so non-UTF-8 names survive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    /// Full path of the file.
    pub path: PathBuf,
    /// Size in bytes.
    pub size: u64,
    /// Last modification time, if the platform reports it.
    pub modified: Option<SystemTime>,
    /// Creation time, if the platform reports it.
    pub created: Option<SystemTime>,
    /// File category from the extension.
    pub kind: FileKind,
}

impl FileEntry {
    /// Builds an entry from a path and its metadata (not following symlinks).
    pub fn from_metadata(path: PathBuf, meta: &Metadata) -> Self {
        let kind = FileKind::from_path(&path);
        Self {
            size: meta.len(),
            modified: meta.modified().ok(),
            created: meta.created().ok(),
            kind,
            path,
        }
    }

    /// The file name for display. Invalid UTF-8 bytes become U+FFFD; the path itself is unchanged.
    pub fn name_lossy(&self) -> Cow<'_, str> {
        match self.path.file_name() {
            Some(name) => name.to_string_lossy(),
            None => Cow::Borrowed(""),
        }
    }

    /// Modification time as nanoseconds since 1970, or 0 when unknown. Used as part of file identity.
    pub fn mtime_ns(&self) -> i64 {
        mtime_ns_of(self.modified)
    }

    /// The lowercase extension, or an empty string when there is none.
    pub fn extension_lossy(&self) -> String {
        match self.path.extension() {
            Some(ext) => ext.to_string_lossy().to_ascii_lowercase(),
            None => String::new(),
        }
    }
}

/// Nanoseconds since 1970 for a time, or 0 when unknown or before 1970.
pub fn mtime_ns_of(time: Option<SystemTime>) -> i64 {
    match time.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()) {
        Some(since) => i64::try_from(since.as_nanos()).unwrap_or(i64::MAX),
        None => 0,
    }
}
