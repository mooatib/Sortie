//! Product logic for Sortie. No UI code lives here.

pub mod db;
pub mod decision;
pub mod error;
pub mod file_entry;
pub mod format;
pub mod hash;
pub mod metadata;
pub mod preview;
pub mod scan;
pub mod session;
pub mod sort;
pub mod thumbnail;

pub use decision::{Counters, Decision};
pub use error::{MetadataError, PreviewError, ScanError};
pub use file_entry::{FileEntry, FileKind};
pub use metadata::{Metadata, read_metadata};
pub use scan::{ScanOptions, ScanResult, scan};
pub use session::{Change, Filter, Row, Session};
pub use sort::{SortKey, SortOrder, sort_entries};
