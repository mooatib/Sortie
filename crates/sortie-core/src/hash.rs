//! Quick content fingerprint used to re-link a file after it was moved or renamed.

use std::cmp::min;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// Bytes read from the start and from the end of a file.
const CHUNK: u64 = 64 * 1024;

/// A 32-byte BLAKE3 fingerprint.
pub type QuickHash = [u8; 32];

/// Fingerprint of a file: its size, plus the first and last 64 KiB. Files up to 128 KiB are
/// hashed in full. This is cheap enough for large RAW files, and unlikely to collide.
pub fn quick_hash(path: &Path) -> io::Result<QuickHash> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut hasher = blake3::Hasher::new();
    hasher.update(&len.to_le_bytes());

    if len <= 2 * CHUNK {
        let mut all = Vec::with_capacity(len as usize);
        file.read_to_end(&mut all)?;
        hasher.update(&all);
    } else {
        let mut head = vec![0u8; min(len, CHUNK) as usize];
        file.read_exact(&mut head)?;
        hasher.update(&head);
        file.seek(SeekFrom::Start(len - CHUNK))?;
        let mut tail = vec![0u8; CHUNK as usize];
        file.read_exact(&mut tail)?;
        hasher.update(&tail);
    }
    Ok(*hasher.finalize().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_content_same_hash_and_size_matters() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = dir.path().join("a.bin");
        let b = dir.path().join("b.bin");
        std::fs::write(&a, b"hello").expect("write");
        std::fs::write(&b, b"hello").expect("write");
        assert_eq!(quick_hash(&a).expect("hash"), quick_hash(&b).expect("hash"));

        std::fs::write(&b, b"hello!").expect("write");
        assert_ne!(quick_hash(&a).expect("hash"), quick_hash(&b).expect("hash"));
    }

    #[test]
    fn large_file_hashes_head_and_tail_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let size = 3 * CHUNK as usize;
        let base = vec![7u8; size];
        let a = dir.path().join("a.bin");
        std::fs::write(&a, &base).expect("write");

        // A change in the middle is outside the sampled bytes: the fingerprint stays the same.
        let mut middle = base.clone();
        middle[size / 2] = 9;
        let b = dir.path().join("b.bin");
        std::fs::write(&b, &middle).expect("write");
        assert_eq!(quick_hash(&a).expect("hash"), quick_hash(&b).expect("hash"));

        // A change at the end is inside the sampled tail: the fingerprint differs.
        let mut end = base;
        end[size - 1] = 9;
        std::fs::write(&b, &end).expect("write");
        assert_ne!(quick_hash(&a).expect("hash"), quick_hash(&b).expect("hash"));
    }

    #[test]
    fn missing_file_is_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(quick_hash(&dir.path().join("gone.raf")).is_err());
    }
}
