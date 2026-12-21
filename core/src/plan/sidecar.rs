use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{OperationPlan, PlanItem, PlannedSidecar, SidecarBase, SkipReason, Skipped, collide};
use crate::tags::Label;
use crate::xmp::{XmpMetadata, render_sidecar, sidecar_path};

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

fn read_existing(path: &Path) -> Result<Option<Vec<u8>>, SkipReason> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(SkipReason::SidecarUnreadable(
                "the sidecar is a link".to_string(),
            ));
        }
        Ok(_) => {}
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

fn choose_base(target: &Path, source_sidecar: &Path) -> Result<Base, SkipReason> {
    if let Some(bytes) = read_existing(target)? {
        let previous_hash = *blake3::hash(&bytes).as_bytes();
        return Ok(Base {
            existing: Some(bytes),
            kind: SidecarBase::Merge { previous_hash },
        });
    }
    if source_sidecar != target
        && let Some(bytes) = read_existing(source_sidecar)?
    {
        let hash = *blake3::hash(&bytes).as_bytes();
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

fn build(item: &PlanItem, media: PathBuf, path: PathBuf) -> Result<PlannedSidecar, SkipReason> {
    let base = choose_base(&path, &sidecar_path(&item.path))?;
    let content = render_sidecar(base.existing.as_deref(), &metadata_of(item))
        .map_err(|err| SkipReason::SidecarUnreadable(err.to_string()))?;
    Ok(PlannedSidecar {
        media,
        path,
        content,
        base: base.kind,
    })
}

pub(super) fn plan_sidecar(
    plan: &mut OperationPlan,
    file_claims: &collide::Claims,
    claims: &mut SidecarClaims,
    item: &PlanItem,
    media: PathBuf,
) {
    if !has_something_to_write(item) {
        return;
    }
    let path = sidecar_path(&media);
    if file_claims.files.contains(&collide::key(&path)) {
        plan.skipped.push(Skipped {
            source: item.path.clone(),
            reason: SkipReason::SidecarNameTaken,
        });
        return;
    }
    if !claims.0.insert(collide::key(&path)) {
        plan.skipped.push(Skipped {
            source: item.path.clone(),
            reason: SkipReason::SidecarShared,
        });
        return;
    }
    match build(item, media, path) {
        Ok(sidecar) => plan.sidecars.push(sidecar),
        Err(reason) => plan.skipped.push(Skipped {
            source: item.path.clone(),
            reason,
        }),
    }
}
