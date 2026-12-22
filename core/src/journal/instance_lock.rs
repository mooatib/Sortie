use std::ffi::OsString;
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct InstanceLock {
    _file: File,
}

impl InstanceLock {
    pub fn try_acquire(db_path: &Path) -> io::Result<Option<InstanceLock>> {
        let path = lock_path(db_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(InstanceLock { _file: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(err)) => Err(err),
        }
    }
}

fn lock_path(db_path: &Path) -> PathBuf {
    let mut name: OsString = db_path.as_os_str().to_os_string();
    name.push(".lock");
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_instance_cannot_take_the_lock_while_the_first_holds_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = dir.path().join("data").join("sortie.db");
        let first = InstanceLock::try_acquire(&db).expect("first");
        assert!(first.is_some());
        let second = InstanceLock::try_acquire(&db).expect("second");
        assert!(second.is_none());
    }

    #[test]
    fn the_lock_is_free_again_once_the_holder_is_dropped() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = dir.path().join("sortie.db");
        let first = InstanceLock::try_acquire(&db).expect("first");
        drop(first);
        let again = InstanceLock::try_acquire(&db).expect("again");
        assert!(again.is_some());
    }
}
