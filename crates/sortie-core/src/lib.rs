//! Product logic for Sortie. No UI code lives here.

pub mod error;
pub mod file_entry;
pub mod format;
pub mod scan;
pub mod sort;

pub use error::ScanError;
pub use file_entry::{FileEntry, FileKind};
pub use scan::{ScanOptions, ScanResult, scan};
pub use sort::{SortKey, SortOrder, sort_entries};
