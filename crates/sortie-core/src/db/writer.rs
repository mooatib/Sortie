//! Saves queued decisions in one transaction. Runs on a background thread.

use std::path::Path;

use rusqlite::{Connection, params};

use super::DbError;
use super::path_codec::encode_path;
use super::store::folder_id;
use crate::decision::Decision;
use crate::hash::quick_hash;
use crate::session::Change;

/// Writes `changes` for the folder at `root` in one transaction. Either all land or none do.
///
/// A change to `Undecided` deletes the row. Any other change upserts it and computes the
/// quick fingerprint, so the file can be re-linked later if it is moved.
pub fn write_changes(
    conn: &mut Connection,
    root: &Path,
    changes: &[Change],
) -> Result<(), DbError> {
    let tx = conn.transaction()?;
    let folder = folder_id(&tx, root)?;
    for change in changes {
        // Changes come from a session for this root, so the prefix always strips.
        let rel = change.path.strip_prefix(root).unwrap_or(&change.path);
        let rel_bytes = encode_path(rel);
        match change.decision {
            Decision::Undecided => {
                tx.execute(
                    "DELETE FROM files WHERE folder_id = ?1 AND rel_path = ?2",
                    params![folder, rel_bytes],
                )?;
            }
            decision => {
                let hash = quick_hash(&change.path).ok();
                tx.execute(
                    "INSERT INTO files (folder_id, rel_path, size, mtime_ns, quick_hash, decision)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT (folder_id, rel_path) DO UPDATE SET
                         size = excluded.size,
                         mtime_ns = excluded.mtime_ns,
                         quick_hash = COALESCE(excluded.quick_hash, files.quick_hash),
                         decision = excluded.decision",
                    params![
                        folder,
                        rel_bytes,
                        i64::try_from(change.size).unwrap_or(i64::MAX),
                        change.mtime_ns,
                        hash.as_ref().map(|h| h.as_slice()),
                        decision.to_db(),
                    ],
                )?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::db::open_in_memory;
    use crate::db::store::load_rows;

    fn file(dir: &Path, name: &str, body: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, body).expect("write test file");
        path
    }

    fn change(path: PathBuf, decision: Decision) -> Change {
        let size = std::fs::metadata(&path).expect("stat").len();
        Change {
            path,
            size,
            mtime_ns: 0,
            decision,
        }
    }

    #[test]
    fn write_then_read_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut conn = open_in_memory().expect("db");
        let keep = file(dir.path(), "keep.jpg", b"aaaa");
        write_changes(&mut conn, dir.path(), &[change(keep, Decision::Keep)]).expect("write");

        let folder = folder_id(&conn, dir.path()).expect("folder");
        let rows = load_rows(&conn, folder).expect("load");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].rel_path, PathBuf::from("keep.jpg"));
        assert_eq!(rows[0].decision, Decision::Keep);
        assert!(
            rows[0].quick_hash.is_some(),
            "fingerprint stored for re-linking"
        );
    }

    #[test]
    fn undecided_deletes_the_row() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut conn = open_in_memory().expect("db");
        let path = file(dir.path(), "x.jpg", b"1");
        write_changes(
            &mut conn,
            dir.path(),
            &[change(path.clone(), Decision::Reject)],
        )
        .expect("write");
        write_changes(&mut conn, dir.path(), &[change(path, Decision::Undecided)]).expect("write");

        let folder = folder_id(&conn, dir.path()).expect("folder");
        assert!(load_rows(&conn, folder).expect("load").is_empty());
    }

    #[test]
    fn later_change_to_same_file_wins_within_a_batch() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut conn = open_in_memory().expect("db");
        let path = file(dir.path(), "y.jpg", b"1");
        let batch = [
            change(path.clone(), Decision::Keep),
            change(path, Decision::Reject),
        ];
        write_changes(&mut conn, dir.path(), &batch).expect("write");

        let folder = folder_id(&conn, dir.path()).expect("folder");
        let rows = load_rows(&conn, folder).expect("load");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].decision, Decision::Reject);
    }
}
