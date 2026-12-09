//! Turns paths into bytes for the database and back, without losing non-UTF-8 names.
//!
//! Unix: the raw bytes of the path. Windows: the UTF-16 code units, little-endian.
//! Both round-trip exactly, which `String` conversion would not guarantee.

use std::path::{Path, PathBuf};

/// Encodes a path as bytes for a BLOB column.
#[cfg(unix)]
pub fn encode_path(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

/// Decodes bytes written by [`encode_path`] on the same platform.
#[cfg(unix)]
pub fn decode_path(bytes: &[u8]) -> PathBuf {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(OsStr::from_bytes(bytes))
}

/// Encodes a path as bytes for a BLOB column.
#[cfg(windows)]
pub fn encode_path(path: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str()
        .encode_wide()
        .flat_map(|unit| unit.to_le_bytes())
        .collect()
}

/// Decodes bytes written by [`encode_path`] on the same platform.
#[cfg(windows)]
pub fn decode_path(bytes: &[u8]) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    PathBuf::from(std::ffi::OsString::from_wide(&units))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_path_round_trips() {
        let path = PathBuf::from("photos/été/IMG_0001.JPG");
        assert_eq!(decode_path(&encode_path(&path)), path);
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_path_round_trips_exactly() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let path = PathBuf::from(OsStr::from_bytes(b"dir/caf\xe9\xff.jpg"));
        let bytes = encode_path(&path);
        assert_eq!(bytes, b"dir/caf\xe9\xff.jpg");
        assert_eq!(decode_path(&bytes), path);
    }

    #[test]
    fn empty_path_encodes_to_nothing() {
        assert!(encode_path(Path::new("")).is_empty());
        assert_eq!(decode_path(&[]), PathBuf::new());
    }
}
