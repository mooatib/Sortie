use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

use crate::hash::QuickHash;

const BUFFER: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopyOutcome {
    pub size: u64,
    pub hash: QuickHash,
}

#[derive(Debug, thiserror::Error)]
pub enum CopyError {
    #[error("the source file is gone")]
    SourceVanished,
    #[error("a file already exists at the destination")]
    DestinationExists,
    #[error("cannot read the source: {0}")]
    Source(#[source] io::Error),
    #[error("cannot write the destination: {0}")]
    Destination(#[source] io::Error),
    #[error("the copy does not match the source")]
    VerifyFailed,
}

pub fn hash_file(path: &Path) -> io::Result<(u64, QuickHash)> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0u8; BUFFER];
    let mut size: u64 = 0;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += read as u64;
    }
    Ok((size, *hasher.finalize().as_bytes()))
}

pub fn fingerprint(path: &Path) -> io::Result<(u64, QuickHash)> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(path)?;
        let bytes = target.as_os_str().as_encoded_bytes();
        return Ok((bytes.len() as u64, *blake3::hash(bytes).as_bytes()));
    }
    hash_file(path)
}

pub fn copy_file(source: &Path, destination: &Path) -> Result<CopyOutcome, CopyError> {
    copy_file_with(source, destination, &mut || Ok(()))
}

pub fn copy_file_with(
    source: &Path,
    destination: &Path,
    on_created: &mut dyn FnMut() -> io::Result<()>,
) -> Result<CopyOutcome, CopyError> {
    let mut input = File::open(source).map_err(|err| match err.kind() {
        io::ErrorKind::NotFound => CopyError::SourceVanished,
        _ => CopyError::Source(err),
    })?;
    let output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .map_err(|err| match err.kind() {
            io::ErrorKind::AlreadyExists => CopyError::DestinationExists,
            _ => CopyError::Destination(err),
        })?;
    if let Err(err) = on_created() {
        drop(output);
        let _ = fs::remove_file(destination);
        return Err(CopyError::Destination(err));
    }
    match stream_and_verify(&mut input, output, destination) {
        Ok(outcome) => Ok(outcome),
        Err(err) => {
            let _ = fs::remove_file(destination);
            Err(err)
        }
    }
}

fn stream_and_verify(
    input: &mut File,
    mut output: File,
    destination: &Path,
) -> Result<CopyOutcome, CopyError> {
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0u8; BUFFER];
    let mut size: u64 = 0;
    loop {
        let read = input.read(&mut buffer).map_err(CopyError::Source)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        output
            .write_all(&buffer[..read])
            .map_err(CopyError::Destination)?;
        size += read as u64;
    }
    output.flush().map_err(CopyError::Destination)?;
    output.sync_all().map_err(CopyError::Destination)?;
    drop(output);
    let hash = *hasher.finalize().as_bytes();
    let (written_size, written_hash) = hash_file(destination).map_err(CopyError::Destination)?;
    if written_size != size || written_hash != hash {
        return Err(CopyError::VerifyFailed);
    }
    if let Ok(modified) = input.metadata().and_then(|meta| meta.modified()) {
        let _ = File::options()
            .write(true)
            .open(destination)
            .and_then(|file| file.set_modified(modified));
    }
    let permissions = input.metadata().map_err(CopyError::Source)?.permissions();
    fs::set_permissions(destination, permissions).map_err(CopyError::Destination)?;
    sync_parent_folder(destination).map_err(CopyError::Destination)?;
    Ok(CopyOutcome { size, hash })
}

#[cfg(unix)]
fn sync_parent_folder(destination: &Path) -> io::Result<()> {
    match destination.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => {
            match File::open(parent).and_then(|folder| folder.sync_all()) {
                Err(err) if is_sync_unsupported(&err) => Ok(()),
                other => other,
            }
        }
        _ => Ok(()),
    }
}

#[cfg(unix)]
fn is_sync_unsupported(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported
    )
}

#[cfg(not(unix))]
fn sync_parent_folder(_destination: &Path) -> io::Result<()> {
    Ok(())
}
