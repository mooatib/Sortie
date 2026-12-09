use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use super::copy::{copy_file, hash_file};
use super::mv::move_file;
use super::run::RunReport;
use super::{Journal, JournalError, JournalOp, Trash};
use crate::hash::QuickHash;
use crate::plan::{PlannedSidecar, SidecarBase};

struct Written {
    size: u64,
    hash: QuickHash,
}

pub(super) fn temp_path_for(target: &Path, op_id: i64) -> PathBuf {
    let mut name = OsString::from(".");
    name.push(target.file_name().unwrap_or_default());
    name.push(format!(".sortie-{op_id}.tmp"));
    target.with_file_name(name)
}

fn write_temp(temp: &Path, content: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp)
        .map_err(|err| format!("cannot create the temporary sidecar: {err}"))?;
    let result = file
        .write_all(content)
        .and_then(|()| file.flush())
        .and_then(|()| file.sync_all());
    drop(file);
    if let Err(err) = result {
        let _ = fs::remove_file(temp);
        return Err(format!("cannot write the temporary sidecar: {err}"));
    }
    Ok(())
}

fn publish_new(planned: &PlannedSidecar, op_id: i64, trash: &dyn Trash) -> Result<(), String> {
    let temp = temp_path_for(&planned.path, op_id);
    write_temp(&temp, &planned.content)?;
    move_file(&temp, &planned.path, trash).map_err(|err| {
        let _ = fs::remove_file(&temp);
        err.to_string()
    })?;
    Ok(())
}

fn replace_existing(planned: &PlannedSidecar, op_id: i64) -> Result<(), String> {
    let temp = temp_path_for(&planned.path, op_id);
    write_temp(&temp, &planned.content)?;
    fs::rename(&temp, &planned.path).map_err(|err| {
        let _ = fs::remove_file(&temp);
        format!("cannot replace the sidecar: {err}")
    })
}

fn back_up(
    journal: &Journal<'_>,
    op: &JournalOp,
    planned: &PlannedSidecar,
    previous_hash: &QuickHash,
    backups: &Path,
) -> Result<(), String> {
    fs::create_dir_all(backups).map_err(|err| format!("cannot create the backup folder: {err}"))?;
    let mut name = OsString::from(format!("{}-", op.id));
    name.push(planned.path.file_name().unwrap_or_default());
    let backup = backups.join(name);
    let copied = copy_file(&planned.path, &backup)
        .map_err(|err| format!("cannot back up the sidecar: {err}"))?;
    if copied.hash != *previous_hash {
        let _ = fs::remove_file(&backup);
        return Err("the sidecar changed since it was planned".to_string());
    }
    journal
        .set_source(op.id, &backup)
        .map_err(|err| err.to_string())
}

fn merge_over(
    journal: &Journal<'_>,
    op: &JournalOp,
    planned: &PlannedSidecar,
    previous_hash: &QuickHash,
    backups: &Path,
) -> Result<(), String> {
    match hash_file(&planned.path) {
        Ok((_, hash)) if hash == *previous_hash => {}
        Ok(_) => return Err("the sidecar changed since it was planned".to_string()),
        Err(err) => return Err(format!("cannot read the sidecar: {err}")),
    }
    back_up(journal, op, planned, previous_hash, backups)?;
    replace_existing(planned, op.id)
}

fn verify_source(path: &Path, expected: &QuickHash) -> Result<(), String> {
    match hash_file(path) {
        Ok((_, hash)) if hash == *expected => Ok(()),
        Ok(_) => Err("the source sidecar changed since it was planned".to_string()),
        Err(err) => Err(format!("cannot read the source sidecar: {err}")),
    }
}

fn apply(
    journal: &Journal<'_>,
    op: &JournalOp,
    planned: &PlannedSidecar,
    backups: &Path,
    trash: &dyn Trash,
) -> Result<Written, String> {
    match &planned.base {
        SidecarBase::New => publish_new(planned, op.id, trash)?,
        SidecarBase::FromSource { path, hash } => {
            verify_source(path, hash)?;
            publish_new(planned, op.id, trash)?;
        }
        SidecarBase::Merge { previous_hash } => {
            merge_over(journal, op, planned, previous_hash, backups)?;
        }
    }
    Ok(Written {
        size: planned.content.len() as u64,
        hash: *blake3::hash(&planned.content).as_bytes(),
    })
}

pub(super) fn write_sidecar(
    journal: &Journal<'_>,
    op: &JournalOp,
    planned: &PlannedSidecar,
    backups: &Path,
    trash: &dyn Trash,
    report: &mut RunReport,
) -> Result<(), JournalError> {
    journal.mark_started(op.id)?;
    match apply(journal, op, planned, backups, trash) {
        Ok(written) => {
            journal.mark_done(op.id, written.size, &written.hash)?;
            report.sidecars += 1;
        }
        Err(message) => {
            journal.mark_failed(op.id, &message)?;
            report.failed.push((planned.path.clone(), message));
        }
    }
    Ok(())
}

pub(super) fn skip_sidecar(journal: &Journal<'_>, op: &JournalOp) -> Result<(), JournalError> {
    journal.mark_skipped(op.id, "its file was not processed")
}
