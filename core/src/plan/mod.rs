pub mod date;
pub mod pattern;
pub mod preview;

mod collide;
mod sidecar;

use std::io;
use std::path::{Path, PathBuf};

use crate::decision::Decision;
use crate::hash::QuickHash;
use crate::session::Row;
use crate::tags::{Label, Rating, TagSet};

pub use date::CivilDate;
pub use pattern::{FolderPattern, PatternError, PatternInput};
pub use preview::{Anchor, DestinationGroup, PlanPreview, PreviewRow, path_within};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Strategy {
    #[default]
    Copy,
    Move,
    OrganizeInPlace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputSettings {
    pub strategy: Strategy,
    pub target: Option<PathBuf>,
    pub pattern: FolderPattern,
    pub move_rejected: bool,
    pub write_sidecars: bool,
}

impl Default for OutputSettings {
    fn default() -> Self {
        Self {
            strategy: Strategy::default(),
            target: None,
            pattern: FolderPattern::default(),
            move_rejected: true,
            write_sidecars: true,
        }
    }
}

pub const REJECTED_DIR: &str = "_rejected";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanItem {
    pub path: PathBuf,
    pub date: Option<CivilDate>,
    pub tags: TagSet,
    pub rating: Rating,
    pub label: Label,
}

impl PlanItem {
    fn from_row(row: &Row, date: Option<CivilDate>) -> Self {
        Self {
            path: row.entry.path.clone(),
            date,
            tags: row.tags.clone(),
            rating: row.rating,
            label: row.label,
        }
    }
}

pub fn keep_items(
    rows: &[Row],
    mut date_of: impl FnMut(&Row) -> Option<CivilDate>,
) -> Vec<PlanItem> {
    rows.iter()
        .filter(|row| row.decision == Decision::Keep)
        .map(|row| PlanItem::from_row(row, date_of(row)))
        .collect()
}

pub fn reject_items(
    rows: &[Row],
    mut date_of: impl FnMut(&Row) -> Option<CivilDate>,
) -> Vec<PlanItem> {
    rows.iter()
        .filter(|row| row.decision == Decision::Reject)
        .map(|row| PlanItem::from_row(row, date_of(row)))
        .collect()
}

pub fn items_at(
    rows: &[Row],
    indices: &[usize],
    mut date_of: impl FnMut(&Row) -> Option<CivilDate>,
) -> Vec<PlanItem> {
    indices
        .iter()
        .filter_map(|&ix| rows.get(ix))
        .map(|row| PlanItem::from_row(row, date_of(row)))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpKind {
    Copy,
    Move,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedOp {
    pub kind: OpKind,
    pub source: PathBuf,
    pub destination: PathBuf,
    pub collision_suffixed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SkipReason {
    #[error("already at the destination")]
    AlreadyAtDestination,
    #[error("the source file is gone")]
    SourceVanished,
    #[error("cannot be checked: {0}")]
    Unreadable(String),
    #[error("a file is in the way of a destination folder")]
    ParentIsFile,
    #[error("the path has no file name")]
    NoFileName,
    #[error("the sidecar was not written: {0}")]
    SidecarUnreadable(String),
    #[error("the sidecar belongs to another user")]
    SidecarNotOwned,
    #[error("the sidecar is shared with another file of the same name")]
    SidecarShared,
    #[error("the sidecar name is taken by another planned file")]
    SidecarNameTaken,
    #[error("the existing sidecar was not moved along: {0}")]
    SidecarNotMoved(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub source: PathBuf,
    pub reason: SkipReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    #[error("no target folder chosen")]
    NoTarget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidecarBase {
    New,
    FromSource { path: PathBuf, hash: QuickHash },
    Merge { previous_hash: QuickHash },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedSidecar {
    pub media: PathBuf,
    pub path: PathBuf,
    pub content: Vec<u8>,
    pub base: SidecarBase,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedSidecarMove {
    pub media: PathBuf,
    pub source: PathBuf,
    pub destination: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OperationPlan {
    pub operations: Vec<PlannedOp>,
    pub sidecar_moves: Vec<PlannedSidecarMove>,
    pub sidecars: Vec<PlannedSidecar>,
    pub skipped: Vec<Skipped>,
    pub sidecar_problems: Vec<Skipped>,
    pub dirs_to_create: Vec<PathBuf>,
}

impl OperationPlan {
    pub fn copy_count(&self) -> usize {
        self.count(OpKind::Copy)
    }

    pub fn move_count(&self) -> usize {
        self.count(OpKind::Move)
    }

    pub fn collision_count(&self) -> usize {
        self.operations
            .iter()
            .filter(|op| op.collision_suffixed)
            .count()
    }

    pub fn sidecar_count(&self) -> usize {
        self.sidecars.len()
    }

    pub fn sidecar_merge_count(&self) -> usize {
        self.sidecars
            .iter()
            .filter(|sidecar| matches!(sidecar.base, SidecarBase::Merge { .. }))
            .count()
    }

    pub fn sidecar_move_count(&self) -> usize {
        self.sidecar_moves.len()
    }

    fn count(&self, kind: OpKind) -> usize {
        self.operations.iter().filter(|op| op.kind == kind).count()
    }
}

pub fn build_plan(
    items: &[PlanItem],
    rejects: &[PlanItem],
    root: &Path,
    settings: &OutputSettings,
) -> Result<OperationPlan, PlanError> {
    let kept_base = match settings.strategy {
        Strategy::Copy | Strategy::Move => settings.target.as_deref(),
        Strategy::OrganizeInPlace => Some(root),
    };
    let kind = match settings.strategy {
        Strategy::Copy => OpKind::Copy,
        Strategy::Move | Strategy::OrganizeInPlace => OpKind::Move,
    };
    let base = match kept_base {
        Some(base) => base,
        None if items.is_empty() => root,
        None => return Err(PlanError::NoTarget),
    };
    let mut plan = OperationPlan::default();
    let mut claims = collide::Claims::default();
    let mut sidecar_claims = sidecar::SidecarClaims::default();
    let mut deferred: Vec<(&PlanItem, PathBuf, sidecar::SidecarMode)> = Vec::new();
    for item in items {
        let rel = settings.pattern.render(&PatternInput {
            date: item.date,
            tags: &item.tags,
        });
        if let Some(media) = plan_into(&mut plan, &mut claims, item, base.join(rel), kind) {
            let mode = sidecar::SidecarMode {
                write: settings.write_sidecars,
                moves: kind == OpKind::Move,
            };
            deferred.push((item, media, mode));
        }
    }
    if settings.move_rejected {
        let rejected_dir = root.join(REJECTED_DIR);
        for item in rejects {
            let media = plan_into(
                &mut plan,
                &mut claims,
                item,
                rejected_dir.clone(),
                OpKind::Move,
            );
            if let Some(media) = media {
                let mode = sidecar::SidecarMode {
                    write: false,
                    moves: true,
                };
                deferred.push((item, media, mode));
            }
        }
    }
    for (item, media, mode) in deferred {
        sidecar::plan_sidecar(&mut plan, &claims, &mut sidecar_claims, item, media, mode);
    }
    Ok(plan)
}

fn plan_into(
    plan: &mut OperationPlan,
    claims: &mut collide::Claims,
    item: &PlanItem,
    dest_dir: PathBuf,
    kind: OpKind,
) -> Option<PathBuf> {
    match plan_one(item, &dest_dir, kind, claims, &mut plan.dirs_to_create) {
        Ok(op) => {
            let media = op.destination.clone();
            plan.operations.push(op);
            Some(media)
        }
        Err(SkipReason::AlreadyAtDestination) => {
            plan.skipped.push(Skipped {
                source: item.path.clone(),
                reason: SkipReason::AlreadyAtDestination,
            });
            Some(item.path.clone())
        }
        Err(reason) => {
            plan.skipped.push(Skipped {
                source: item.path.clone(),
                reason,
            });
            None
        }
    }
}

fn plan_one(
    item: &PlanItem,
    dest_dir: &Path,
    kind: OpKind,
    claims: &mut collide::Claims,
    dirs: &mut Vec<PathBuf>,
) -> Result<PlannedOp, SkipReason> {
    let file_name = item.path.file_name().ok_or(SkipReason::NoFileName)?;
    match std::fs::symlink_metadata(&item.path) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(SkipReason::SourceVanished),
        Err(e) => return Err(SkipReason::Unreadable(e.to_string())),
    }
    if is_same_file(&dest_dir.join(file_name), &item.path) {
        return Err(SkipReason::AlreadyAtDestination);
    }
    let missing = collide::missing_dirs(dest_dir, claims)?;
    let (destination, suffixed) = collide::free_name(dest_dir, file_name, claims)?;
    for dir in missing {
        claims.dirs.insert(collide::key(&dir));
        dirs.push(dir);
    }
    claims.files.insert(collide::key(&destination));
    Ok(PlannedOp {
        kind,
        source: item.path.clone(),
        destination,
        collision_suffixed: suffixed,
    })
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
