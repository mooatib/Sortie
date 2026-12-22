use std::borrow::Cow;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileKind {
    Image,
    Raw,
    Video,
    Other,
}

impl FileKind {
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

    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Raw => "RAW",
            Self::Video => "Video",
            Self::Other => "Other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub kind: FileKind,
}

impl FileEntry {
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

    pub fn name_lossy(&self) -> Cow<'_, str> {
        match self.path.file_name() {
            Some(name) => name.to_string_lossy(),
            None => Cow::Borrowed(""),
        }
    }

    pub fn mtime_ns(&self) -> i64 {
        mtime_ns_of(self.modified)
    }

    pub fn extension_cmp(&self, other: &Self) -> std::cmp::Ordering {
        let (a, b) = (self.extension_raw(), other.extension_raw());
        a.bytes()
            .map(|byte| byte.to_ascii_lowercase())
            .cmp(b.bytes().map(|byte| byte.to_ascii_lowercase()))
    }

    fn extension_raw(&self) -> Cow<'_, str> {
        match self.path.extension() {
            Some(ext) => ext.to_string_lossy(),
            None => Cow::Borrowed(""),
        }
    }

    pub fn extension_lossy(&self) -> String {
        match self.path.extension() {
            Some(ext) => ext.to_string_lossy().to_ascii_lowercase(),
            None => String::new(),
        }
    }
}

pub fn mtime_ns_of(time: Option<SystemTime>) -> i64 {
    match time.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()) {
        Some(since) => i64::try_from(since.as_nanos()).unwrap_or(i64::MAX),
        None => 0,
    }
}
