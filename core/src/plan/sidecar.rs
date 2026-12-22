use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{
    OperationPlan, PlanItem, PlannedSidecar, PlannedSidecarMove, SidecarBase, SkipReason, Skipped,
    collide,
};
use crate::tags::Label;
use crate::xmp::{XmpMetadata, existing_sidecar_path, render_sidecar};

#[derive(Debug, Default)]
pub(super) struct SidecarClaims(HashSet<String>);

fn has_something_to_write(item: &PlanItem) -> bool {
    item.rating.stars() > 0 || item.label != Label::None || !item.tags.is_empty()
}

fn metadata_of(item: &PlanItem) -> XmpMetadata {
    XmpMetadata {
        rating: item.rating,
        label: item.label,
        keywords: item.tags.iter().map(str::to_string).collect(),
    }
}

#[cfg(unix)]
fn current_owner() -> Option<u32> {
    Some(rustix::process::geteuid().as_raw())
}

#[cfg(not(unix))]
fn current_owner() -> Option<u32> {
    None
}

#[cfg(unix)]
fn owner_of(meta: &fs::Metadata) -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    Some(meta.uid())
}

#[cfg(not(unix))]
fn owner_of(_meta: &fs::Metadata) -> Option<u32> {
    None
}

pub(super) fn read_existing(
    path: &Path,
    owner: Option<u32>,
) -> Result<Option<Vec<u8>>, SkipReason> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(SkipReason::SidecarUnreadable(
                "the sidecar is a link".to_string(),
            ));
        }
        Ok(meta) => {
            if let (Some(expected), Some(actual)) = (owner, owner_of(&meta))
                && expected != actual
            {
                return Err(SkipReason::SidecarNotOwned);
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(SkipReason::SidecarUnreadable(err.to_string())),
    }
    fs::read(path)
        .map(Some)
        .map_err(|err| SkipReason::SidecarUnreadable(err.to_string()))
}

struct Base {
    existing: Option<Vec<u8>>,
    kind: SidecarBase,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct SidecarMode {
    pub write: bool,
    pub moves: bool,
}

fn choose_base(
    target: &Path,
    source_sidecar: &Path,
    owner: Option<u32>,
    moved: bool,
) -> Result<Base, SkipReason> {
    if let Some(bytes) = read_existing(target, owner)? {
        let previous_hash = *blake3::hash(&bytes).as_bytes();
        return Ok(Base {
            existing: Some(bytes),
            kind: SidecarBase::Merge { previous_hash },
        });
    }
    if source_sidecar != target
        && let Some(bytes) = read_existing(source_sidecar, owner)?
    {
        let hash = *blake3::hash(&bytes).as_bytes();
        if moved {
            return Ok(Base {
                existing: Some(bytes),
                kind: SidecarBase::Merge {
                    previous_hash: hash,
                },
            });
        }
        return Ok(Base {
            existing: Some(bytes),
            kind: SidecarBase::FromSource {
                path: source_sidecar.to_path_buf(),
                hash,
            },
        });
    }
    Ok(Base {
        existing: None,
        kind: SidecarBase::New,
    })
}

fn build(
    item: &PlanItem,
    media: PathBuf,
    path: PathBuf,
    owner: Option<u32>,
    moved: bool,
) -> Result<PlannedSidecar, SkipReason> {
    let base = choose_base(&path, &existing_sidecar_path(&item.path), owner, moved)?;
    let content = render_sidecar(base.existing.as_deref(), &metadata_of(item))
        .map_err(|err| SkipReason::SidecarUnreadable(err.to_string()))?;
    Ok(PlannedSidecar {
        media,
        path,
        content,
        base: base.kind,
    })
}

fn exists(path: &Path) -> Result<bool, SkipReason> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(SkipReason::SidecarNotMoved(err.to_string())),
    }
}

fn check_movable(source: &Path, target: &Path) -> Result<bool, SkipReason> {
    if !exists(source)? {
        return Ok(false);
    }
    if fs::symlink_metadata(source).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(SkipReason::SidecarNotMoved(
            "the sidecar is a link".to_string(),
        ));
    }
    if exists(target)? {
        return Err(SkipReason::SidecarNotMoved(
            "a sidecar is already at the destination".to_string(),
        ));
    }
    Ok(true)
}

fn skip(plan: &mut OperationPlan, item: &PlanItem, reason: SkipReason) {
    plan.sidecar_problems.push(Skipped {
        source: item.path.clone(),
        reason,
    });
}

pub(super) fn plan_sidecar(
    plan: &mut OperationPlan,
    file_claims: &collide::Claims,
    claims: &mut SidecarClaims,
    item: &PlanItem,
    media: PathBuf,
    mode: SidecarMode,
) {
    let write = mode.write && has_something_to_write(item);
    let path = existing_sidecar_path(&media);
    let source_sidecar = existing_sidecar_path(&item.path);
    let moves = mode.moves && media != item.path && source_sidecar != path;
    let movable = moves
        && match check_movable(&source_sidecar, &path) {
            Ok(found) => found,
            Err(reason) => {
                skip(plan, item, reason);
                false
            }
        };
    if !write && !movable {
        return;
    }
    if file_claims.files.contains(&collide::key(&path)) {
        skip(plan, item, SkipReason::SidecarNameTaken);
        return;
    }
    if movable
        && !claims
            .0
            .insert(format!("source:{}", collide::key(&source_sidecar)))
    {
        skip(plan, item, SkipReason::SidecarShared);
        return;
    }
    if !claims.0.insert(collide::key(&path)) {
        skip(plan, item, SkipReason::SidecarShared);
        return;
    }
    if movable {
        plan.sidecar_moves.push(PlannedSidecarMove {
            media: media.clone(),
            source: source_sidecar,
            destination: path.clone(),
        });
    }
    if !write {
        return;
    }
    match build(item, media, path, current_owner(), movable) {
        Ok(sidecar) => plan.sidecars.push(sidecar),
        Err(reason) => skip(plan, item, reason),
    }
}
