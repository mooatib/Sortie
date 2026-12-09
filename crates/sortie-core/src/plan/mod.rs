//! Turns the kept files, an output strategy, a target folder and a folder pattern into an
//! `OperationPlan`. Planning reads the filesystem (to find name collisions) but never writes
//! it. Nothing here copies or moves a file.

pub mod date;
pub mod pattern;

mod collide;

use std::io;
use std::path::{Path, PathBuf};

use crate::decision::Decision;
use crate::session::Row;
use crate::tags::TagSet;

pub use date::CivilDate;
pub use pattern::{FolderPattern, PatternError, PatternInput};

/// What happens to the kept files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Strategy {
    /// Copy into the target folder; the originals stay.
    #[default]
    Copy,
    /// Move into the target folder.
    Move,
    /// Move into pattern folders inside the opened folder itself.
    OrganizeInPlace,
}

/// The user's choices on the Process screen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OutputSettings {
    /// Copy, move or organize in place.
    pub strategy: Strategy,
    /// Where Copy and Move put files. Organize in place ignores it.
    pub target: Option<PathBuf>,
    /// How files are grouped into folders below the base folder.
    pub pattern: FolderPattern,
}

/// One file to plan for. The caller supplies the date, so planning reads no file contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanItem {
    /// Full path of the source file.
    pub path: PathBuf,
    /// The file's date, if known.
    pub date: Option<CivilDate>,
    /// The file's tags.
    pub tags: TagSet,
}

impl PlanItem {
    /// An item for `row`, with the date the caller found for it.
    fn from_row(row: &Row, date: Option<CivilDate>) -> Self {
        Self {
            path: row.entry.path.clone(),
            date,
            tags: row.tags.clone(),
        }
    }
}

/// Items for every row marked Keep, in row order. `date_of` is asked once per kept row.
pub fn keep_items(
    rows: &[Row],
    mut date_of: impl FnMut(&Row) -> Option<CivilDate>,
) -> Vec<PlanItem> {
    rows.iter()
        .filter(|row| row.decision == Decision::Keep)
        .map(|row| PlanItem::from_row(row, date_of(row)))
        .collect()
}

/// Items for the rows at `indices`, in the order given. Out-of-range indices are skipped.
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

/// What a planned operation does to its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpKind {
    /// Copy the file; the source stays.
    Copy,
    /// Move the file.
    Move,
}

/// One copy or move that would run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedOp {
    /// Copy or move.
    pub kind: OpKind,
    /// The existing file.
    pub source: PathBuf,
    /// Where it would go. Never an existing path.
    pub destination: PathBuf,
    /// True if a ` (2)` style suffix was added because the name was taken.
    pub collision_suffixed: bool,
}

/// Why a file is not part of the plan.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SkipReason {
    /// The file is already where the plan would put it.
    #[error("already at the destination")]
    AlreadyAtDestination,
    /// The file no longer exists.
    #[error("the source file is gone")]
    SourceVanished,
    /// The source or a destination folder cannot be inspected (permissions, I/O error).
    #[error("cannot be checked: {0}")]
    Unreadable(String),
    /// A file sits where a destination folder is needed.
    #[error("a file is in the way of a destination folder")]
    ParentIsFile,
    /// The source path has no file name.
    #[error("the path has no file name")]
    NoFileName,
}

/// A file left out of the plan, with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// The source file.
    pub source: PathBuf,
    /// Why it is not planned.
    pub reason: SkipReason,
}

/// Why no plan could be made at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    /// Copy and Move need a target folder and none was chosen.
    #[error("no target folder chosen")]
    NoTarget,
}

/// Everything a Process run would do. Built by `build_plan`; running it is a later step.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OperationPlan {
    /// Operations, in input order.
    pub operations: Vec<PlannedOp>,
    /// Files left out, with reasons.
    pub skipped: Vec<Skipped>,
    /// Folders that do not exist yet and would be created, parents before children.
    pub dirs_to_create: Vec<PathBuf>,
}

impl OperationPlan {
    /// Number of planned copies.
    pub fn copy_count(&self) -> usize {
        self.count(OpKind::Copy)
    }

    /// Number of planned moves.
    pub fn move_count(&self) -> usize {
        self.count(OpKind::Move)
    }

    /// Number of operations whose name got a suffix.
    pub fn collision_count(&self) -> usize {
        self.operations
            .iter()
            .filter(|op| op.collision_suffixed)
            .count()
    }

    fn count(&self, kind: OpKind) -> usize {
        self.operations.iter().filter(|op| op.kind == kind).count()
    }
}

/// Plans `items` for `settings`. `root` is the opened folder: the base for Organize in place.
/// Reads the filesystem only; writes nothing. Items are handled in input order, so the same
/// input on the same disk always gives the same plan.
pub fn build_plan(
    items: &[PlanItem],
    root: &Path,
    settings: &OutputSettings,
) -> Result<OperationPlan, PlanError> {
    let (base, kind) = match settings.strategy {
        Strategy::Copy => (
            settings.target.as_deref().ok_or(PlanError::NoTarget)?,
            OpKind::Copy,
        ),
        Strategy::Move => (
            settings.target.as_deref().ok_or(PlanError::NoTarget)?,
            OpKind::Move,
        ),
        Strategy::OrganizeInPlace => (root, OpKind::Move),
    };
    let mut plan = OperationPlan::default();
    // Paths (lower-cased) that earlier items in this plan already use. Lower-casing makes the plan safe on case-insensitive filesystems.
    let mut claims = collide::Claims::default();
    for item in items {
        match plan_one(
            item,
            base,
            kind,
            settings,
            &mut claims,
            &mut plan.dirs_to_create,
        ) {
            Ok(op) => plan.operations.push(op),
            Err(reason) => plan.skipped.push(Skipped {
                source: item.path.clone(),
                reason,
            }),
        }
    }
    Ok(plan)
}

/// Plans one item, or says why not. `claims` and `dirs` grow only when it succeeds.
fn plan_one(
    item: &PlanItem,
    base: &Path,
    kind: OpKind,
    settings: &OutputSettings,
    claims: &mut collide::Claims,
    dirs: &mut Vec<PathBuf>,
) -> Result<PlannedOp, SkipReason> {
    let file_name = item.path.file_name().ok_or(SkipReason::NoFileName)?;
    match std::fs::symlink_metadata(&item.path) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(SkipReason::SourceVanished),
        Err(e) => return Err(SkipReason::Unreadable(e.to_string())),
    }
    let rel = settings.pattern.render(&PatternInput {
        date: item.date,
        tags: &item.tags,
    });
    let dest_dir = base.join(rel);
    if is_same_file(&dest_dir.join(file_name), &item.path) {
        return Err(SkipReason::AlreadyAtDestination);
    }
    let missing = collide::missing_dirs(&dest_dir, claims)?;
    let (destination, suffixed) = collide::free_name(&dest_dir, file_name, claims)?;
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

/// True if both paths name the same existing file. Equal paths match at once; otherwise the
/// canonical (real-case, symlink-free) paths are compared, which also catches a different
/// capitalisation on case-insensitive filesystems but not on case-sensitive ones.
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
