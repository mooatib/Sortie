//! The in-memory session for one open folder: its rows, decisions and unsaved changes.
//! Pure logic, no database and no UI.

use std::path::{Path, PathBuf};

use crate::decision::{Counters, Decision};
use crate::file_entry::FileEntry;
use crate::sort::{SortKey, SortOrder, sort_by_entry};

/// One file in the session with its current decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The file as the scan found it.
    pub entry: FileEntry,
    /// Current verdict.
    pub decision: Decision,
}

/// Which rows the list shows (FLT-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// Every file.
    All,
    /// Only files with this decision.
    Only(Decision),
}

impl Filter {
    /// True if a row with `decision` passes the filter.
    pub fn matches(self, decision: Decision) -> bool {
        match self {
            Self::All => true,
            Self::Only(wanted) => wanted == decision,
        }
    }
}

/// A decision that has not been written to the database yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Full path of the file.
    pub path: PathBuf,
    /// Size at the time of the decision.
    pub size: u64,
    /// Modification time at the time of the decision, in nanoseconds since 1970.
    pub mtime_ns: i64,
    /// The new decision.
    pub decision: Decision,
}

/// Rows of an open folder, plus the decisions waiting to be saved.
#[derive(Debug)]
pub struct Session {
    root: PathBuf,
    rows: Vec<Row>,
    pending: Vec<Change>,
}

impl Session {
    /// A session for `root` holding `rows`. Nothing is pending yet.
    pub fn new(root: PathBuf, rows: Vec<Row>) -> Self {
        Self {
            root,
            rows,
            pending: Vec::new(),
        }
    }

    /// The folder this session belongs to.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// All rows, in their current order.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Sorts the rows in place.
    pub fn sort(&mut self, key: SortKey, order: SortOrder) {
        sort_by_entry(&mut self.rows, |row| &row.entry, key, order);
    }

    /// Sets the decision of the row at `index`. Returns false if nothing changed.
    /// A real change is queued for saving.
    pub fn set_decision(&mut self, index: usize, decision: Decision) -> bool {
        let Some(row) = self.rows.get_mut(index) else {
            return false;
        };
        if row.decision == decision {
            return false;
        }
        row.decision = decision;
        self.pending.push(Change {
            path: row.entry.path.clone(),
            size: row.entry.size,
            mtime_ns: row.entry.mtime_ns(),
            decision,
        });
        true
    }

    /// Totals over all rows, ignoring the filter (LST-04).
    pub fn counters(&self) -> Counters {
        Counters::from_decisions(self.rows.iter().map(|row| row.decision))
    }

    /// Indices into `rows()` of the rows that pass `filter`, in order.
    pub fn visible(&self, filter: Filter) -> Vec<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| filter.matches(row.decision))
            .map(|(ix, _)| ix)
            .collect()
    }

    /// Removes and returns the queued changes, for the writer.
    pub fn take_pending(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.pending)
    }

    /// Puts changes back at the front of the queue after a failed write, so none are lost.
    pub fn restore_pending(&mut self, mut changes: Vec<Change>) {
        changes.append(&mut self.pending);
        self.pending = changes;
    }

    /// Number of changes waiting to be saved.
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::file_entry::FileKind;

    fn row(name: &str, size: u64, decision: Decision) -> Row {
        Row {
            entry: FileEntry {
                path: PathBuf::from("/folder").join(name),
                size,
                modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(10)),
                created: None,
                kind: FileKind::from_path(Path::new(name)),
            },
            decision,
        }
    }

    fn session() -> Session {
        Session::new(
            PathBuf::from("/folder"),
            vec![
                row("a.jpg", 1, Decision::Keep),
                row("b.jpg", 2, Decision::Undecided),
                row("c.raf", 3, Decision::Reject),
                row("d.jpg", 4, Decision::Undecided),
            ],
        )
    }

    #[test]
    fn counters_count_each_decision() {
        let counters = session().counters();
        assert_eq!(counters.total, 4);
        assert_eq!(counters.kept, 1);
        assert_eq!(counters.rejected, 1);
        assert_eq!(counters.undecided, 2);
    }

    #[test]
    fn setting_a_decision_queues_one_change() {
        let mut s = session();
        assert!(s.set_decision(1, Decision::Keep));
        assert!(
            !s.set_decision(1, Decision::Keep),
            "same decision is not a change"
        );
        assert!(
            !s.set_decision(99, Decision::Keep),
            "out of range is ignored"
        );

        let pending = s.take_pending();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].path, PathBuf::from("/folder/b.jpg"));
        assert_eq!(pending[0].decision, Decision::Keep);
        assert_eq!(pending[0].size, 2);
        assert_eq!(s.pending_len(), 0);
    }

    #[test]
    fn filter_shows_only_matching_rows() {
        let s = session();
        assert_eq!(s.visible(Filter::All), vec![0, 1, 2, 3]);
        assert_eq!(s.visible(Filter::Only(Decision::Keep)), vec![0]);
        assert_eq!(s.visible(Filter::Only(Decision::Reject)), vec![2]);
        assert_eq!(s.visible(Filter::Only(Decision::Undecided)), vec![1, 3]);
    }

    #[test]
    fn restore_pending_keeps_order_before_newer_changes() {
        let mut s = session();
        s.set_decision(0, Decision::Reject);
        let first = s.take_pending();
        s.set_decision(1, Decision::Keep);
        s.restore_pending(first);
        let pending = s.take_pending();
        assert_eq!(pending[0].path, PathBuf::from("/folder/a.jpg"));
        assert_eq!(pending[1].path, PathBuf::from("/folder/b.jpg"));
    }

    #[test]
    fn sort_reorders_rows_with_their_decisions() {
        let mut s = session();
        s.sort(SortKey::Size, SortOrder::Descending);
        let names: Vec<_> = s.rows().iter().map(|r| r.entry.size).collect();
        assert_eq!(names, vec![4, 3, 2, 1]);
        assert_eq!(s.rows()[1].decision, Decision::Reject);
    }
}
