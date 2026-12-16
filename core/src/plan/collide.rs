use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};

use super::SkipReason;

#[derive(Debug, Default)]
pub(super) struct Claims {
    pub(super) files: HashSet<String>,
    pub(super) dirs: HashSet<String>,
}

pub(super) fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn exists(path: &Path) -> Result<bool, SkipReason> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotADirectory => Err(SkipReason::ParentIsFile),
        Err(e) => Err(SkipReason::Unreadable(e.to_string())),
    }
}

pub(super) fn missing_dirs(dest_dir: &Path, claims: &Claims) -> Result<Vec<PathBuf>, SkipReason> {
    let mut missing: Vec<PathBuf> = Vec::new();
    for dir in dest_dir.ancestors() {
        if dir.as_os_str().is_empty() {
            break;
        }
        match std::fs::metadata(dir) {
            Ok(meta) if meta.is_dir() => break,
            Ok(_) => return Err(SkipReason::ParentIsFile),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if std::fs::symlink_metadata(dir).is_ok() {
                    return Err(SkipReason::ParentIsFile);
                }
                missing.push(dir.to_path_buf());
            }
            Err(e) if e.kind() == io::ErrorKind::NotADirectory => {
                return Err(SkipReason::ParentIsFile);
            }
            Err(e) => return Err(SkipReason::Unreadable(e.to_string())),
        }
    }
    missing.reverse();
    if missing.iter().any(|dir| claims.files.contains(&key(dir))) {
        return Err(SkipReason::ParentIsFile);
    }
    missing.retain(|dir| !claims.dirs.contains(&key(dir)));
    Ok(missing)
}

pub(super) fn free_name(
    dest_dir: &Path,
    file_name: &OsStr,
    claims: &Claims,
) -> Result<(PathBuf, bool), SkipReason> {
    let first = dest_dir.join(file_name);
    if !taken(&first, claims)? {
        return Ok((first, false));
    }
    let path = Path::new(file_name);
    let stem = path.file_stem().unwrap_or(file_name);
    let ext = path.extension();
    let mut n: u64 = 2;
    loop {
        let mut name = OsString::from(stem);
        name.push(format!(" ({n})"));
        if let Some(ext) = ext {
            name.push(".");
            name.push(ext);
        }
        let candidate = dest_dir.join(name);
        if !taken(&candidate, claims)? {
            return Ok((candidate, true));
        }
        n += 1;
    }
}

fn taken(path: &Path, claims: &Claims) -> Result<bool, SkipReason> {
    let k = key(path);
    Ok(claims.files.contains(&k) || claims.dirs.contains(&k) || exists(path)?)
}
