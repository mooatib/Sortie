use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rusqlite::Connection;

use super::copy::copy_file;
use super::{Journal, JournalError, JournalKind, JournalOp, RunState};
use crate::plan::OperationPlan;

#[derive(Debug, Clone, Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub finished: usize,
    pub total: usize,
    pub current: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReport {
    pub run_id: i64,
    pub done: usize,
    pub failed: Vec<(PathBuf, String)>,
    pub cancelled: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("moving files cannot be run yet")]
    MoveNotSupported,
    #[error(transparent)]
    Journal(#[from] JournalError),
}

pub fn execute(
    plan: &OperationPlan,
    conn: &Connection,
    cancel: &CancelFlag,
    progress: &mut dyn FnMut(Progress),
) -> Result<RunReport, RunError> {
    if plan.move_count() > 0 {
        return Err(RunError::MoveNotSupported);
    }
    let journal = Journal::new(conn);
    let run_id = journal.begin_run(plan)?;
    let ops = journal.ops_of(run_id)?;
    let total = ops.iter().filter(|op| op.kind == JournalKind::Copy).count();
    let mut report = RunReport {
        run_id,
        done: 0,
        failed: Vec::new(),
        cancelled: false,
    };
    let mut finished = 0;
    for op in &ops {
        if cancel.is_cancelled() {
            report.cancelled = true;
            break;
        }
        match op.kind {
            JournalKind::Mkdir => make_dir(&journal, op, &mut report)?,
            JournalKind::Copy => {
                progress(Progress {
                    finished,
                    total,
                    current: op.source.clone().unwrap_or_default(),
                });
                copy_one(&journal, op, &mut report)?;
                finished += 1;
            }
        }
    }
    let state = if report.cancelled {
        RunState::Cancelled
    } else {
        RunState::Finished
    };
    journal.finish_run(run_id, state)?;
    Ok(report)
}

fn make_dir(
    journal: &Journal<'_>,
    op: &JournalOp,
    report: &mut RunReport,
) -> Result<(), JournalError> {
    journal.mark_started(op.id)?;
    match fs::create_dir(&op.destination) {
        Ok(()) => journal.mark_done(op.id, 0, &[0; 32]),
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists && op.destination.is_dir() => {
            journal.mark_skipped(op.id, "the folder already existed")
        }
        Err(err) => {
            let message = format!("cannot create the folder: {err}");
            journal.mark_failed(op.id, &message)?;
            report.failed.push((op.destination.clone(), message));
            Ok(())
        }
    }
}

pub(super) fn copy_one(
    journal: &Journal<'_>,
    op: &JournalOp,
    report: &mut RunReport,
) -> Result<(), JournalError> {
    let Some(source) = &op.source else {
        let message = "the operation has no source".to_string();
        journal.mark_failed(op.id, &message)?;
        report.failed.push((op.destination.clone(), message));
        return Ok(());
    };
    if let Err(err) = journal.mark_started(op.id) {
        report.failed.push((source.clone(), err.to_string()));
        return Ok(());
    }
    match copy_file(source, &op.destination) {
        Ok(outcome) => {
            journal.mark_done(op.id, outcome.size, &outcome.hash)?;
            report.done += 1;
        }
        Err(err) => {
            let message = err.to_string();
            journal.mark_failed(op.id, &message)?;
            report.failed.push((source.clone(), message));
        }
    }
    Ok(())
}
