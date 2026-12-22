use std::fs;
use std::io;
use std::path::Path;

use super::Trash;
use super::copy::{CopyError, copy_file, fingerprint};
use crate::hash::QuickHash;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveOutcome {
    pub size: u64,
    pub hash: QuickHash,
    pub across_devices: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum MoveError {
    #[error("the source file is gone")]
    SourceVanished,
    #[error("a file already exists at the destination")]
    DestinationExists,
    #[error("cannot inspect the source: {0}")]
    Source(#[source] io::Error),
    #[error("cannot move the file: {0}")]
    Rename(#[source] io::Error),
    #[error("a link cannot be moved to another drive")]
    LinkAcrossDevices,
    #[error("{0}")]
    Copy(#[from] CopyError),
    #[error("the original could not be sent to the trash, so nothing was moved: {0}")]
    OriginalKept(String),
}

pub fn move_file(
    source: &Path,
    destination: &Path,
    trash: &dyn Trash,
) -> Result<MoveOutcome, MoveError> {
    move_with(source, destination, trash, &rename_without_replacing)
}

fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    match fs::hard_link(from, to) {
        Ok(()) => fs::remove_file(from).inspect_err(|_| {
            let _ = fs::remove_file(to);
        }),
        Err(err)
            if matches!(
                err.kind(),
                io::ErrorKind::AlreadyExists | io::ErrorKind::CrossesDevices
            ) =>
        {
            Err(err)
        }
        Err(_) if fs::symlink_metadata(to).is_ok() => Err(io::ErrorKind::AlreadyExists.into()),
        Err(_) => fs::rename(from, to),
    }
}

pub(super) fn move_with(
    source: &Path,
    destination: &Path,
    trash: &dyn Trash,
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> Result<MoveOutcome, MoveError> {
    let meta = fs::symlink_metadata(source).map_err(|err| match err.kind() {
        io::ErrorKind::NotFound => MoveError::SourceVanished,
        _ => MoveError::Source(err),
    })?;
    if fs::symlink_metadata(destination).is_ok() {
        return Err(MoveError::DestinationExists);
    }
    let (size, hash) = fingerprint(source).map_err(MoveError::Source)?;
    match rename(source, destination) {
        Ok(()) => Ok(MoveOutcome {
            size,
            hash,
            across_devices: false,
        }),
        Err(err) if err.kind() == io::ErrorKind::CrossesDevices => {
            if meta.file_type().is_symlink() {
                return Err(MoveError::LinkAcrossDevices);
            }
            let copied = copy_file(source, destination)?;
            if let Err(err) = trash.trash(source) {
                let _ = fs::remove_file(destination);
                return Err(MoveError::OriginalKept(err.to_string()));
            }
            Ok(MoveOutcome {
                size: copied.size,
                hash: copied.hash,
                across_devices: true,
            })
        }
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => Err(MoveError::DestinationExists),
        Err(err) => Err(MoveError::Rename(err)),
    }
}
