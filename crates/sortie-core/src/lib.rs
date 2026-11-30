//! Product logic for Sortie. No UI code lives here.

pub mod db;
pub mod decision;
pub mod error;
pub mod file_entry;
pub mod format;
pub mod hash;
pub mod preview;
pub mod scan;
pub mod session;
pub mod sort;

pub use decision::{Counters, Decision};
pub use error::{PreviewError, ScanError};
pub use file_entry::{FileEntry, FileKind};
pub use scan::{ScanOptions, ScanResult, scan};
pub use session::{Change, Filter, Row, Session};
pub use sort::{SortKey, SortOrder, sort_entries};
