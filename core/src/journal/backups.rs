use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::{Journal, JournalError, OpState, Trash};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SweepReport {
    pub removed: usize,
    pub problems: Vec<(PathBuf, String)>,
}

pub fn sweep_backups(
    conn: &Connection,
    backups: &Path,
    trash: &dyn Trash,
) -> Result<SweepReport, JournalError> {
    let journal = Journal::new(conn);
    let mut report = SweepReport::default();
    if !journal.running_runs()?.is_empty() {
        return Ok(report);
    }
    let mut needed: HashSet<PathBuf> = HashSet::new();
    for state in [
        OpState::Planned,
        OpState::Started,
        OpState::Done,
        OpState::UndoFailed,
    ] {
        needed.extend(
            journal
                .ops_in_state(state)?
                .into_iter()
                .filter_map(|op| op.source),
        );
    }
    let Ok(entries) = fs::read_dir(backups) else {
        return Ok(report);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_file = entry
            .file_type()
            .map(|kind| kind.is_file())
            .unwrap_or(false);
        if !is_file || needed.contains(&path) {
            continue;
        }
        match trash.trash(&path) {
            Ok(()) => report.removed += 1,
            Err(err) => report.problems.push((path, err.to_string())),
        }
    }
    Ok(report)
}
