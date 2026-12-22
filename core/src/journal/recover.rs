use std::fs;
use std::io;

use rusqlite::Connection;

use super::copy::{fingerprint, hash_file};
use super::sidecar::temp_path_for;
use super::{Journal, JournalError, JournalKind, JournalOp, OpState, RunState};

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

pub fn recover_interrupted(conn: &Connection) -> Result<RecoverReport, RecoverError> {
    let journal = Journal::new(conn);
    let mut report = RecoverReport::default();
    let mut interrupted = journal.ops_in_state(OpState::Started)?;
    interrupted.extend(journal.ops_in_state(OpState::Created)?);
    for op in interrupted {
        let completed = match op.kind {
            JournalKind::Copy => recover_copy(&journal, &op)?,
            JournalKind::Move => recover_move(&journal, &op)?,
            JournalKind::Mkdir => recover_mkdir(&journal, &op)?,
            JournalKind::SidecarMove => recover_move(&journal, &op)?,
            JournalKind::Sidecar => recover_sidecar(&journal, &op)?,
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

fn recover_sidecar(journal: &Journal<'_>, op: &JournalOp) -> Result<bool, JournalError> {
    remove_own_temp(op);
    let written = match (hash_file(&op.destination), op.size, op.hash) {
        (Ok((size, hash)), Some(planned_size), Some(planned_hash)) => {
            (size == planned_size && hash == planned_hash).then_some((size, hash))
        }
        _ => None,
    };
    match written {
        Some((size, hash)) => {
            journal.mark_done(op.id, size, &hash)?;
            Ok(true)
        }
        None => {
            journal.mark_failed(op.id, "interrupted: the sidecar was left as is")?;
            Ok(false)
        }
    }
}

fn remove_own_temp(op: &JournalOp) {
    let temp = temp_path_for(&op.destination, op.id);
    if fs::symlink_metadata(&temp).is_ok_and(|meta| meta.is_file()) {
        let _ = fs::remove_file(&temp);
    }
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

fn recover_copy(journal: &Journal<'_>, op: &JournalOp) -> Result<bool, JournalError> {
    match fs::symlink_metadata(&op.destination) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            journal.mark_failed(op.id, "interrupted before the copy was written")?;
            return Ok(false);
        }
        _ => {}
    }
    let destination = hash_file(&op.destination).ok();
    let source = op.source.as_deref().and_then(|path| hash_file(path).ok());
    match (destination, source) {
        (Some((size, hash)), Some(source_fingerprint)) if (size, hash) == source_fingerprint => {
            journal.mark_done(op.id, size, &hash)?;
            Ok(true)
        }
        (_, Some(_)) if op.state == OpState::Created => {
            let _ = fs::remove_file(&op.destination);
            journal.mark_failed(
                op.id,
                "interrupted: the partial copy was removed because the journal proved it was created by this run",
            )?;
            Ok(false)
        }
        _ => {
            journal.mark_failed(
                op.id,
                "interrupted: the file at the destination could not be verified and was left in place",
            )?;
            Ok(false)
        }
    }
}

fn recover_move(journal: &Journal<'_>, op: &JournalOp) -> Result<bool, JournalError> {
    let destination = fs::symlink_metadata(&op.destination);
    let source_present = op
        .source
        .as_deref()
        .is_some_and(|path| fs::symlink_metadata(path).is_ok());
    match (destination, source_present) {
        (Ok(_), false) => match fingerprint(&op.destination) {
            Ok((size, hash)) => {
                journal.mark_done(op.id, size, &hash)?;
                Ok(true)
            }
            Err(_) => {
                journal.mark_failed(
                    op.id,
                    "interrupted: the moved file could not be read to verify it",
                )?;
                Ok(false)
            }
        },
        (Err(_), true) => {
            journal.mark_failed(op.id, "interrupted before the file was moved")?;
            Ok(false)
        }
        (Ok(_), true) => {
            journal.mark_failed(
                op.id,
                "interrupted: the file exists at both places and both were left in place",
            )?;
            Ok(false)
        }
        (Err(_), false) => {
            journal.mark_failed(op.id, "interrupted: the file could not be found")?;
            Ok(false)
        }
    }
}
