mod backups;
mod copy;
mod instance_lock;
mod model;
mod mv;
mod recover;
mod run;
mod sidecar;
#[cfg(test)]
mod tests;
mod trash;
mod undo;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::db::path_codec::{decode_path, encode_path};
use crate::hash::QuickHash;
use crate::plan::OperationPlan;

pub use backups::{SweepReport, sweep_backups};
pub use copy::{CopyError, CopyOutcome, copy_file, copy_file_with, hash_file};
pub use instance_lock::InstanceLock;
pub use model::{JournalKind, JournalOp, OpState, RunState};
pub use mv::{MoveError, MoveOutcome, move_file};
pub use recover::{RecoverError, RecoverReport, recover_interrupted};
pub use run::{CancelFlag, Progress, RunError, RunReport, execute};
pub use trash::{OsTrash, Trash, TrashError};
pub use undo::{UndoError, UndoReport, undo_run};

#[derive(Debug, thiserror::Error)]
pub enum JournalError {
    #[error("journal database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("journal data is damaged: {0}")]
    Corrupt(String),
}

pub struct Journal<'a> {
    conn: &'a Connection,
}

impl<'a> Journal<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    pub fn begin_run(&self, plan: &OperationPlan) -> Result<i64, JournalError> {
        let created_ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX))
            .unwrap_or(0);
        let tx = self.conn.unchecked_transaction()?;
        let run_kind = if plan.move_count() > 0 {
            JournalKind::Move
        } else {
            JournalKind::Copy
        };
        tx.execute(
            "INSERT INTO runs (kind, created_ns, state) VALUES (?1, ?2, ?3)",
            params![run_kind.as_str(), created_ns, RunState::Running.as_str()],
        )?;
        let run_id = tx.last_insert_rowid();
        let mut seq: i64 = 0;
        {
            let mut insert = tx.prepare(
                "INSERT INTO journal_ops (run_id, seq, kind, source, destination, state)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for dir in &plan.dirs_to_create {
                insert.execute(params![
                    run_id,
                    seq,
                    JournalKind::Mkdir.as_str(),
                    Option::<Vec<u8>>::None,
                    encode_path(dir),
                    OpState::Planned.as_str(),
                ])?;
                seq += 1;
            }
            for op in &plan.operations {
                insert.execute(params![
                    run_id,
                    seq,
                    JournalKind::from(op.kind).as_str(),
                    encode_path(&op.source),
                    encode_path(&op.destination),
                    OpState::Planned.as_str(),
                ])?;
                seq += 1;
            }
            for moved in &plan.sidecar_moves {
                insert.execute(params![
                    run_id,
                    seq,
                    JournalKind::SidecarMove.as_str(),
                    encode_path(&moved.source),
                    encode_path(&moved.destination),
                    OpState::Planned.as_str(),
                ])?;
                seq += 1;
            }
            for sidecar in &plan.sidecars {
                insert.execute(params![
                    run_id,
                    seq,
                    JournalKind::Sidecar.as_str(),
                    Option::<Vec<u8>>::None,
                    encode_path(&sidecar.path),
                    OpState::Planned.as_str(),
                ])?;
                tx.execute(
                    "UPDATE journal_ops SET size = ?1, hash = ?2 WHERE id = ?3",
                    params![
                        i64::try_from(sidecar.content.len()).unwrap_or(i64::MAX),
                        blake3::hash(&sidecar.content).as_bytes().as_slice(),
                        tx.last_insert_rowid(),
                    ],
                )?;
                seq += 1;
            }
        }
        tx.commit()?;
        Ok(run_id)
    }

    pub fn mark_started(&self, op_id: i64) -> Result<(), JournalError> {
        self.set_state(op_id, OpState::Started)
    }

    pub fn mark_created(&self, op_id: i64) -> Result<(), JournalError> {
        self.set_state(op_id, OpState::Created)
    }

    pub fn mark_done(&self, op_id: i64, size: u64, hash: &QuickHash) -> Result<(), JournalError> {
        self.conn.execute(
            "UPDATE journal_ops SET state = ?1, size = ?2, hash = ?3, error = NULL WHERE id = ?4",
            params![
                OpState::Done.as_str(),
                i64::try_from(size).unwrap_or(i64::MAX),
                hash.as_slice(),
                op_id
            ],
        )?;
        Ok(())
    }

    pub fn set_source(&self, op_id: i64, source: &Path) -> Result<(), JournalError> {
        self.conn.execute(
            "UPDATE journal_ops SET source = ?1 WHERE id = ?2",
            params![encode_path(source), op_id],
        )?;
        Ok(())
    }

    pub fn mark_failed(&self, op_id: i64, error: &str) -> Result<(), JournalError> {
        self.set_state_with_error(op_id, OpState::Failed, error)
    }

    pub fn mark_skipped(&self, op_id: i64, reason: &str) -> Result<(), JournalError> {
        self.set_state_with_error(op_id, OpState::Skipped, reason)
    }

    pub fn mark_undone(&self, op_id: i64) -> Result<(), JournalError> {
        self.set_state(op_id, OpState::Undone)
    }

    pub fn mark_undo_failed(&self, op_id: i64, error: &str) -> Result<(), JournalError> {
        self.set_state_with_error(op_id, OpState::UndoFailed, error)
    }

    pub fn finish_run(&self, run_id: i64, state: RunState) -> Result<(), JournalError> {
        self.conn.execute(
            "UPDATE runs SET state = ?1 WHERE id = ?2",
            params![state.as_str(), run_id],
        )?;
        Ok(())
    }

    pub fn last_undoable_run(&self) -> Result<Option<i64>, JournalError> {
        let id = self
            .conn
            .query_row(
                "SELECT id FROM runs WHERE state IN (?1, ?2, ?3) ORDER BY id DESC LIMIT 1",
                params![
                    RunState::Finished.as_str(),
                    RunState::Cancelled.as_str(),
                    RunState::PartlyUndone.as_str()
                ],
                |row| row.get(0),
            )
            .optional()?;
        Ok(id)
    }

    pub fn run_state(&self, run_id: i64) -> Result<Option<RunState>, JournalError> {
        let text: Option<String> = self
            .conn
            .query_row(
                "SELECT state FROM runs WHERE id = ?1",
                params![run_id],
                |row| row.get(0),
            )
            .optional()?;
        text.as_deref().map(RunState::parse).transpose()
    }

    pub fn running_runs(&self) -> Result<Vec<i64>, JournalError> {
        let mut statement = self
            .conn
            .prepare("SELECT id FROM runs WHERE state = ?1 ORDER BY id")?;
        let ids = statement
            .query_map(params![RunState::Running.as_str()], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    pub fn ops_of(&self, run_id: i64) -> Result<Vec<JournalOp>, JournalError> {
        self.query_ops("WHERE run_id = ?1 ORDER BY seq", params![run_id])
    }

    pub fn ops_in_state(&self, state: OpState) -> Result<Vec<JournalOp>, JournalError> {
        self.query_ops(
            "WHERE state = ?1 ORDER BY run_id, seq",
            params![state.as_str()],
        )
    }

    fn query_ops(
        &self,
        clause: &str,
        args: impl rusqlite::Params,
    ) -> Result<Vec<JournalOp>, JournalError> {
        let sql = format!(
            "SELECT id, run_id, seq, kind, source, destination, state, size, hash, error
             FROM journal_ops {clause}"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let raw = statement
            .query_map(args, |row| {
                Ok(RawOp {
                    id: row.get(0)?,
                    run_id: row.get(1)?,
                    seq: row.get(2)?,
                    kind: row.get(3)?,
                    source: row.get(4)?,
                    destination: row.get(5)?,
                    state: row.get(6)?,
                    size: row.get(7)?,
                    hash: row.get(8)?,
                    error: row.get(9)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        raw.into_iter().map(RawOp::into_op).collect()
    }

    fn set_state(&self, op_id: i64, state: OpState) -> Result<(), JournalError> {
        self.conn.execute(
            "UPDATE journal_ops SET state = ?1 WHERE id = ?2",
            params![state.as_str(), op_id],
        )?;
        Ok(())
    }

    fn set_state_with_error(
        &self,
        op_id: i64,
        state: OpState,
        error: &str,
    ) -> Result<(), JournalError> {
        self.conn.execute(
            "UPDATE journal_ops SET state = ?1, error = ?2 WHERE id = ?3",
            params![state.as_str(), error, op_id],
        )?;
        Ok(())
    }
}

struct RawOp {
    id: i64,
    run_id: i64,
    seq: i64,
    kind: String,
    source: Option<Vec<u8>>,
    destination: Vec<u8>,
    state: String,
    size: Option<i64>,
    hash: Option<Vec<u8>>,
    error: Option<String>,
}

impl RawOp {
    fn into_op(self) -> Result<JournalOp, JournalError> {
        let hash = match self.hash {
            Some(bytes) => Some(QuickHash::try_from(bytes.as_slice()).map_err(|_| {
                JournalError::Corrupt(format!(
                    "operation {} has a hash of the wrong length",
                    self.id
                ))
            })?),
            None => None,
        };
        Ok(JournalOp {
            id: self.id,
            run_id: self.run_id,
            seq: self.seq,
            kind: JournalKind::parse(&self.kind)?,
            source: self.source.as_deref().map(decode_path),
            destination: decode_path(&self.destination),
            state: OpState::parse(&self.state)?,
            size: self.size.and_then(|size| u64::try_from(size).ok()),
            hash,
            error: self.error,
        })
    }
}
