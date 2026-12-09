//! Name collisions and missing folders. Read-only filesystem checks.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};

use super::SkipReason;

/// Paths that earlier operations in the same plan already use, remembered by `key`.
#[derive(Debug, Default)]
pub(super) struct Claims {
    /// Destination files.
    pub(super) files: HashSet<String>,
    /// Folders the plan will create.
    pub(super) dirs: HashSet<String>,
}

/// The case-insensitive key a path is remembered by.
pub(super) fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// True if something exists at `path`. `symlink_metadata` does not follow links, so a broken
/// symlink counts as existing, and we never plan to write through it.
fn exists(path: &Path) -> Result<bool, SkipReason> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotADirectory => Err(SkipReason::ParentIsFile),
        Err(e) => Err(SkipReason::Unreadable(e.to_string())),
    }
}

/// The folders from `dest_dir` upwards that do not exist yet and are not already planned,
/// parents first. Fails if an existing ancestor is not a folder, or if an earlier planned file
/// uses a folder's name.
pub(super) fn missing_dirs(dest_dir: &Path, claims: &Claims) -> Result<Vec<PathBuf>, SkipReason> {
    let mut missing: Vec<PathBuf> = Vec::new();
    for dir in dest_dir.ancestors() {
        if dir.as_os_str().is_empty() {
            break;
        }
        // `metadata` follows symlinks: a link to a folder is a fine parent.
        match std::fs::metadata(dir) {
            Ok(meta) if meta.is_dir() => break,
            Ok(_) => return Err(SkipReason::ParentIsFile),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                // A dangling symlink is "not found" for `metadata` but is in the way.
                if std::fs::symlink_metadata(dir).is_ok() {
                    return Err(SkipReason::ParentIsFile);
                }
                missing.push(dir.to_path_buf());
            }
            // An ancestor of `dir` is a file: the OS says "not a directory".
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
    // Folders an earlier file already plans to create are shared, not created twice.
    missing.retain(|dir| !claims.dirs.contains(&key(dir)));
    Ok(missing)
}

/// A destination in `dest_dir` for `file_name` that is free on disk and in the plan. Adds
/// ` (2)`, ` (3)`... before the extension while the name is taken. The bool says if a suffix
/// was needed.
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
    // `OsString`, not `String`: the name may not be valid UTF-8 and must survive unchanged.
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

/// True if `path` exists on disk or an earlier planned operation uses it.
fn taken(path: &Path, claims: &Claims) -> Result<bool, SkipReason> {
    let k = key(path);
    Ok(claims.files.contains(&k) || claims.dirs.contains(&k) || exists(path)?)
}
