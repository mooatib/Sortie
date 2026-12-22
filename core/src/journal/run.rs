use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rusqlite::Connection;

use super::copy::copy_file_with;
use super::mv::move_file;
use super::sidecar::{skip_sidecar, write_sidecar};
use super::{Journal, JournalError, JournalKind, JournalOp, RunState, Trash};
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
    pub sidecars: usize,
    pub sidecar_moves: usize,
    pub failed: Vec<(PathBuf, String)>,
    pub cancelled: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error(transparent)]
    Journal(#[from] JournalError),
}

pub fn execute(
    plan: &OperationPlan,
    conn: &Connection,
    trash: &dyn Trash,
    backups: &Path,
    cancel: &CancelFlag,
    progress: &mut dyn FnMut(Progress),
) -> Result<RunReport, RunError> {
    let journal = Journal::new(conn);
    let run_id = journal.begin_run(plan)?;
    let ops = journal.ops_of(run_id)?;
    let total = ops
        .iter()
        .filter(|op| matches!(op.kind, JournalKind::Copy | JournalKind::Move))
        .count();
    let mut report = RunReport {
        run_id,
        done: 0,
        sidecars: 0,
        sidecar_moves: 0,
        failed: Vec::new(),
        cancelled: false,
    };
    let mut finished = 0;
    let mut processed: HashSet<PathBuf> = HashSet::new();
    let mut planned_sidecars = plan.sidecars.iter();
    let mut planned_moves = plan.sidecar_moves.iter();
    let planned_destinations: HashSet<&Path> = plan
        .operations
        .iter()
        .map(|op| op.destination.as_path())
        .collect();
    for op in &ops {
        if cancel.is_cancelled() {
            report.cancelled = true;
            break;
        }
        match op.kind {
            JournalKind::Mkdir => make_dir(&journal, op, &mut report)?,
            JournalKind::Copy | JournalKind::Move => {
                progress(Progress {
                    finished,
                    total,
                    current: op.source.clone().unwrap_or_default(),
                });
                let before = report.done;
                transfer_one(&journal, trash, op, &mut report)?;
                if report.done > before {
                    processed.insert(op.destination.clone());
                }
                finished += 1;
            }
            JournalKind::SidecarMove => {
                let Some(planned) = planned_moves.next() else {
                    continue;
                };
                if media_ready(&planned_destinations, &processed, &planned.media) {
                    let before = report.done;
                    transfer_one(&journal, trash, op, &mut report)?;
                    if report.done > before {
                        report.done -= 1;
                        report.sidecar_moves += 1;
                    }
                } else {
                    skip_sidecar(&journal, op)?;
                }
            }
            JournalKind::Sidecar => {
                let Some(planned) = planned_sidecars.next() else {
                    continue;
                };
                if media_ready(&planned_destinations, &processed, &planned.media) {
                    write_sidecar(&journal, op, planned, backups, trash, &mut report)?;
                } else {
                    skip_sidecar(&journal, op)?;
                }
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

fn media_ready(
    planned_destinations: &HashSet<&Path>,
    processed: &HashSet<PathBuf>,
    media: &Path,
) -> bool {
    if processed.contains(media) {
        return true;
    }
    !planned_destinations.contains(media) && fs::symlink_metadata(media).is_ok()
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

pub(super) fn transfer_one(
    journal: &Journal<'_>,
    trash: &dyn Trash,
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
    let outcome = match op.kind {
        JournalKind::Move | JournalKind::SidecarMove => move_file(source, &op.destination, trash)
            .map(|moved| (moved.size, moved.hash))
            .map_err(|err| err.to_string()),
        _ => copy_file_with(source, &op.destination, &mut || {
            journal
                .mark_created(op.id)
                .map_err(|err| io::Error::other(err.to_string()))
        })
        .map(|copied| (copied.size, copied.hash))
        .map_err(|err| err.to_string()),
    };
    match outcome {
        Ok((size, hash)) => {
            journal.mark_done(op.id, size, &hash)?;
            report.done += 1;
        }
        Err(message) => {
            journal.mark_failed(op.id, &message)?;
            report.failed.push((source.clone(), message));
        }
    }
    Ok(())
}
