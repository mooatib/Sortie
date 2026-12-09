use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::copy::hash_file;
use super::{Journal, JournalError, JournalKind, JournalOp, OpState, RunState, Trash};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoReport {
    pub run_id: i64,
    pub undone: usize,
    pub problems: Vec<(PathBuf, String)>,
}

#[derive(Debug, thiserror::Error)]
pub enum UndoError {
    #[error("there is no such run")]
    NoSuchRun,
    #[error(transparent)]
    Journal(#[from] JournalError),
}

pub fn undo_run(
    run_id: i64,
    conn: &Connection,
    trash: &dyn Trash,
) -> Result<UndoReport, UndoError> {
    let journal = Journal::new(conn);
    if journal.run_state(run_id)?.is_none() {
        return Err(UndoError::NoSuchRun);
    }
    let ops = journal.ops_of(run_id)?;
    let mut report = UndoReport {
        run_id,
        undone: 0,
        problems: Vec::new(),
    };
    for op in ops.iter().rev().filter(|op| op.state == OpState::Done) {
        let outcome = match op.kind {
            JournalKind::Copy => undo_copy(op, trash),
            JournalKind::Mkdir => undo_mkdir(&op.destination),
        };
        match outcome {
            Ok(()) => {
                journal.mark_undone(op.id)?;
                report.undone += 1;
            }
            Err(message) => {
                journal.mark_undo_failed(op.id, &message)?;
                report.problems.push((op.destination.clone(), message));
            }
        }
    }
    let state = if report.problems.is_empty() {
        RunState::Undone
    } else {
        RunState::PartlyUndone
    };
    journal.finish_run(run_id, state)?;
    Ok(report)
}

fn undo_copy(op: &JournalOp, trash: &dyn Trash) -> Result<(), String> {
    let destination = &op.destination;
    match fs::symlink_metadata(destination) {
        Ok(_) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err("already gone".to_string());
        }
        Err(err) => return Err(format!("cannot inspect the copy: {err}")),
    }
    if !matches_journal(destination, op) {
        return Err("modified since copy".to_string());
    }
    trash.trash(destination).map_err(|err| err.to_string())
}

fn matches_journal(path: &Path, op: &JournalOp) -> bool {
    match (hash_file(path), op.size, op.hash) {
        (Ok((size, hash)), Some(expected_size), Some(expected_hash)) => {
            size == expected_size && hash == expected_hash
        }
        _ => false,
    }
}

fn undo_mkdir(path: &Path) -> Result<(), String> {
    match fs::remove_dir(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Err("already gone".to_string()),
        Err(err) => Err(format!("folder kept: {err}")),
    }
}
