use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::ScanError;
use crate::file_entry::FileEntry;
use crate::journal::CancelFlag;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanOptions {
    pub include_subfolders: bool,
}

#[derive(Debug, Default)]
pub struct ScanResult {
    pub entries: Vec<FileEntry>,
    pub errors: Vec<ScanError>,
    pub skipped_symlinks: usize,
    pub cancelled: bool,
}

pub fn scan(root: &Path, opts: ScanOptions, cancel: &CancelFlag) -> ScanResult {
    let mut result = ScanResult::default();
    let mut visited: HashSet<(u64, u64)> = HashSet::new();
    if let Ok(meta) = fs::metadata(root) {
        first_visit(&mut visited, &meta);
    }
    let mut pending: Vec<PathBuf> = vec![root.to_path_buf()];

    while let Some(dir) = pending.pop() {
        if cancel.is_cancelled() {
            return cancelled_result();
        }
        let listing = match fs::read_dir(&dir) {
            Ok(listing) => listing,
            Err(source) => {
                result.errors.push(ScanError::ReadDir { path: dir, source });
                continue;
            }
        };
        for item in listing {
            if cancel.is_cancelled() {
                return cancelled_result();
            }
            let item = match item {
                Ok(item) => item,
                Err(source) => {
                    result.errors.push(ScanError::ReadDir {
                        path: dir.clone(),
                        source,
                    });
                    continue;
                }
            };
            let path = item.path();
            let meta = match fs::symlink_metadata(&path) {
                Ok(meta) => meta,
                Err(source) => {
                    result.errors.push(ScanError::Metadata { path, source });
                    continue;
                }
            };
            let file_type = meta.file_type();
            if file_type.is_symlink() {
                result.skipped_symlinks += 1;
            } else if file_type.is_dir() {
                if opts.include_subfolders && first_visit(&mut visited, &meta) {
                    pending.push(path);
                }
            } else if file_type.is_file() {
                result.entries.push(FileEntry::from_metadata(path, &meta));
            }
        }
    }
    result
}

fn cancelled_result() -> ScanResult {
    ScanResult {
        cancelled: true,
        ..ScanResult::default()
    }
}

fn first_visit(visited: &mut HashSet<(u64, u64)>, meta: &fs::Metadata) -> bool {
    match dir_identity(meta) {
        Some(identity) => visited.insert(identity),
        None => true,
    }
}

#[cfg(unix)]
fn dir_identity(meta: &fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
fn dir_identity(_meta: &fs::Metadata) -> Option<(u64, u64)> {
    None
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;

    fn write(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create test folder");
        }
        fs::write(path, bytes).expect("write test file");
    }

    fn names(result: &ScanResult) -> Vec<String> {
        let mut names: Vec<String> = result
            .entries
            .iter()
            .map(|e| e.name_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn top_level_only_without_subfolders() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(&dir.path().join("a.jpg"), b"1234");
        write(&dir.path().join("sub/b.jpg"), b"12");

        let result = scan(
            dir.path(),
            ScanOptions {
                include_subfolders: false,
            },
            &CancelFlag::new(),
        );

        assert_eq!(names(&result), vec!["a.jpg"]);
        assert_eq!(result.entries[0].size, 4);
        assert!(result.errors.is_empty());
    }

    #[test]
    fn nested_folders_with_subfolders() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(&dir.path().join("a.jpg"), b"1");
        write(&dir.path().join("sub/b.raf"), b"2");
        write(&dir.path().join("sub/deeper/c.mp4"), b"3");

        let result = scan(
            dir.path(),
            ScanOptions {
                include_subfolders: true,
            },
            &CancelFlag::new(),
        );

        assert_eq!(names(&result), vec!["a.jpg", "b.raf", "c.mp4"]);
        assert!(result.errors.is_empty());
    }

    #[test]
    fn empty_folder_gives_no_entries() {
        let dir = tempfile::tempdir().expect("tempdir");
        let result = scan(
            dir.path(),
            ScanOptions {
                include_subfolders: true,
            },
            &CancelFlag::new(),
        );
        assert!(result.entries.is_empty());
        assert!(result.errors.is_empty());
    }

    #[test]
    fn missing_root_is_reported_not_panicking() {
        let dir = tempfile::tempdir().expect("tempdir");
        let result = scan(
            &dir.path().join("nope"),
            ScanOptions::default(),
            &CancelFlag::new(),
        );
        assert!(result.entries.is_empty());
        assert_eq!(result.errors.len(), 1);
        assert!(matches!(result.errors[0], ScanError::ReadDir { .. }));
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_counted_and_not_followed() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(&dir.path().join("real/inside.jpg"), b"x");
        std::os::unix::fs::symlink(dir.path().join("real"), dir.path().join("link_dir"))
            .expect("create dir symlink");
        std::os::unix::fs::symlink(
            dir.path().join("real/inside.jpg"),
            dir.path().join("link.jpg"),
        )
        .expect("create file symlink");

        let result = scan(
            dir.path(),
            ScanOptions {
                include_subfolders: true,
            },
            &CancelFlag::new(),
        );

        assert_eq!(names(&result), vec!["inside.jpg"]);
        assert_eq!(result.skipped_symlinks, 2);
        assert!(result.errors.is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn non_utf8_file_name_is_kept_as_bytes() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let dir = tempfile::tempdir().expect("tempdir");
        let raw_name = OsStr::from_bytes(b"caf\xe9.jpg");
        write(&dir.path().join(raw_name), b"x");

        let result = scan(dir.path(), ScanOptions::default(), &CancelFlag::new());

        assert_eq!(result.entries.len(), 1);
        assert_eq!(result.entries[0].path.file_name(), Some(raw_name));
        assert!(result.errors.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_is_recorded_once() {
        let dir = tempfile::tempdir().expect("tempdir");
        let meta = fs::metadata(dir.path()).expect("metadata");
        let mut visited = HashSet::new();
        assert!(first_visit(&mut visited, &meta));
        assert!(!first_visit(&mut visited, &meta));
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_subfolder_is_reported_and_scan_continues() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().expect("tempdir");
        write(&dir.path().join("ok.jpg"), b"x");
        let locked = dir.path().join("locked");
        write(&locked.join("hidden.jpg"), b"x");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("chmod");

        if fs::read_dir(&locked).is_ok() {
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).expect("chmod back");
            return;
        }
        let result = scan(
            dir.path(),
            ScanOptions {
                include_subfolders: true,
            },
            &CancelFlag::new(),
        );
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).expect("chmod back");

        assert_eq!(names(&result), vec!["ok.jpg"]);
        assert_eq!(result.errors.len(), 1);
    }

    #[test]
    fn cancelled_before_start_returns_nothing() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(&dir.path().join("a.jpg"), b"1");
        write(&dir.path().join("sub/b.jpg"), b"2");
        let cancel = CancelFlag::new();
        cancel.cancel();

        let result = scan(
            dir.path(),
            ScanOptions {
                include_subfolders: true,
            },
            &cancel,
        );

        assert!(result.cancelled);
        assert!(result.entries.is_empty());
        assert!(result.errors.is_empty());
    }

    #[test]
    fn uncancelled_scan_is_not_marked_cancelled() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(&dir.path().join("a.jpg"), b"1");

        let result = scan(dir.path(), ScanOptions::default(), &CancelFlag::new());

        assert!(!result.cancelled);
        assert_eq!(result.entries.len(), 1);
    }
}
