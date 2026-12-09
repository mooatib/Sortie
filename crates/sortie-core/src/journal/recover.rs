use std::fs;
use std::io;

use rusqlite::Connection;

use super::copy::hash_file;
use super::{Journal, JournalError, JournalKind, JournalOp, OpState, RunState, Trash};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RecoverReport {
    pub completed: usize,
    pub failed: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum RecoverError {
    #[error(transparent)]
    Journal(#[from] JournalError),
}

pub fn recover_interrupted(
    conn: &Connection,
    trash: &dyn Trash,
) -> Result<RecoverReport, RecoverError> {
    let journal = Journal::new(conn);
    let mut report = RecoverReport::default();
    for op in journal.ops_in_state(OpState::Started)? {
        let completed = match op.kind {
            JournalKind::Copy => recover_copy(&journal, &op, trash)?,
            JournalKind::Mkdir => recover_mkdir(&journal, &op)?,
        };
        if completed {
            report.completed += 1;
        } else {
            report.failed += 1;
        }
    }
    for run_id in journal.running_runs()? {
        journal.finish_run(run_id, RunState::Cancelled)?;
    }
    Ok(report)
}

fn recover_mkdir(journal: &Journal<'_>, op: &JournalOp) -> Result<bool, JournalError> {
    if op.destination.is_dir() {
        journal.mark_done(op.id, 0, &[0; 32])?;
        Ok(true)
    } else {
        journal.mark_failed(op.id, "interrupted before the folder was created")?;
        Ok(false)
    }
}

fn recover_copy(
    journal: &Journal<'_>,
    op: &JournalOp,
    trash: &dyn Trash,
) -> Result<bool, JournalError> {
    match fs::symlink_metadata(&op.destination) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            journal.mark_failed(op.id, "interrupted before the copy was written")?;
            return Ok(false);
        }
        _ => {}
    }
    let destination = hash_file(&op.destination).ok();
    let source = op.source.as_deref().and_then(|path| hash_file(path).ok());
    if let (Some((size, hash)), Some(source_fingerprint)) = (destination, source)
        && (size, hash) == source_fingerprint
    {
        journal.mark_done(op.id, size, &hash)?;
        return Ok(true);
    }
    let message = match trash.trash(&op.destination) {
        Ok(()) => "interrupted: the partial copy was sent to the trash".to_string(),
        Err(err) => format!("interrupted: the partial copy could not be trashed: {err}"),
    };
    journal.mark_failed(op.id, &message)?;
    Ok(false)
}
