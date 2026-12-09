//! Saves queued changes in one transaction. Runs on a background thread.

use std::path::Path;

use rusqlite::{Connection, Transaction, params};

use super::DbError;
use super::path_codec::encode_path;
use super::store::folder_id;
use crate::hash::quick_hash;
use crate::session::Change;
use crate::tags::TagSet;

/// Writes `changes` for the folder at `root` in one transaction. Either all land or none do.
///
/// Each change is a full snapshot of one file. If every part of it is at its default, the
/// file's row is deleted (its tag links go with it). Otherwise the row is upserted, with a
/// quick fingerprint so the file can be re-linked later if it is moved, and its tag links are
/// replaced. Tags no file uses any more are removed at the end.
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
        if change.state.is_default() {
            // `ON DELETE CASCADE` removes the file's rows in `file_tags`.
            tx.execute(
                "DELETE FROM files WHERE folder_id = ?1 AND rel_path = ?2",
                params![folder, rel_bytes],
            )?;
        } else {
            let hash = quick_hash(&change.path).ok();
            tx.execute(
                "INSERT INTO files (folder_id, rel_path, size, mtime_ns, quick_hash, decision, rating, label)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (folder_id, rel_path) DO UPDATE SET
                     size = excluded.size,
                     mtime_ns = excluded.mtime_ns,
                     quick_hash = COALESCE(excluded.quick_hash, files.quick_hash),
                     decision = excluded.decision,
                     rating = excluded.rating,
                     label = excluded.label",
                params![
                    folder,
                    rel_bytes,
                    i64::try_from(change.size).unwrap_or(i64::MAX),
                    change.mtime_ns,
                    hash.as_ref().map(|h| h.as_slice()),
                    change.state.decision.to_db(),
                    change.state.rating.to_db(),
                    change.state.label.to_db(),
                ],
            )?;
            let file_id: i64 = tx.query_row(
                "SELECT id FROM files WHERE folder_id = ?1 AND rel_path = ?2",
                params![folder, rel_bytes],
                |row| row.get(0),
            )?;
            replace_tags(&tx, file_id, &change.state.tags)?;
        }
    }
    // Orphan tags are pruned, so the table only holds names some file still uses.
    tx.execute(
        "DELETE FROM tags WHERE id NOT IN (SELECT tag_id FROM file_tags)",
        [],
    )?;
    tx.commit()?;
    Ok(())
}

/// Makes the file's tag links exactly `tags`. Unknown names are created. A name that differs
/// only in ASCII case from a stored one reuses the stored tag (and its spelling).
fn replace_tags(tx: &Transaction<'_>, file_id: i64, tags: &TagSet) -> Result<(), DbError> {
    tx.execute("DELETE FROM file_tags WHERE file_id = ?1", params![file_id])?;
    for name in tags.iter() {
        tx.execute(
            "INSERT INTO tags (name) VALUES (?1) ON CONFLICT (name) DO NOTHING",
            params![name],
        )?;
        let tag_id: i64 = tx.query_row(
            "SELECT id FROM tags WHERE name = ?1",
            params![name],
            |row| row.get(0),
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO file_tags (file_id, tag_id) VALUES (?1, ?2)",
            params![file_id, tag_id],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::db::open_in_memory;
    use crate::db::store::{load_rows, load_tag_names};
    use crate::decision::Decision;
    use crate::session::{FileState, Row, Session};
    use crate::tags::{Label, Rating};

    fn file(dir: &Path, name: &str, body: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, body).expect("write test file");
        path
    }

    fn state(decision: Decision, stars: u8, label: Label, tags: &[&str]) -> FileState {
        let mut set = TagSet::new();
        for tag in tags {
            set.insert(tag).expect("valid tag");
        }
        FileState {
            decision,
            rating: Rating::new(stars).expect("valid rating"),
            label,
            tags: set,
        }
    }

    fn change(path: PathBuf, decision: Decision) -> Change {
        change_with(path, state(decision, 0, Label::None, &[]))
    }

    fn change_with(path: PathBuf, state: FileState) -> Change {
        let size = std::fs::metadata(&path).expect("stat").len();
        Change {
            path,
            size,
            mtime_ns: 0,
            state,
        }
    }

    fn count(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .expect("count")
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
        assert_eq!(rows[0].state.decision, Decision::Keep);
        assert!(
            rows[0].quick_hash.is_some(),
            "fingerprint stored for re-linking"
        );
    }

    #[test]
    fn rating_label_and_tags_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut conn = open_in_memory().expect("db");
        let path = file(dir.path(), "a.jpg", b"aaaa");
        let wanted = state(Decision::Undecided, 4, Label::Purple, &["Sky", "big sea"]);
        write_changes(&mut conn, dir.path(), &[change_with(path, wanted.clone())]).expect("write");

        let folder = folder_id(&conn, dir.path()).expect("folder");
        let rows = load_rows(&conn, folder).expect("load");
        assert_eq!(rows.len(), 1, "a rating alone keeps the row alive");
        assert_eq!(rows[0].state, wanted);
        assert_eq!(
            load_tag_names(&conn, folder).expect("names"),
            vec!["big sea", "Sky"]
        );
    }

    #[test]
    fn row_is_deleted_only_when_every_part_is_default() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut conn = open_in_memory().expect("db");
        let path = file(dir.path(), "x.jpg", b"1");
        let folder = folder_id(&conn, dir.path()).expect("folder");
        let write = |conn: &mut Connection, st: FileState| {
            write_changes(conn, dir.path(), &[change_with(path.clone(), st)]).expect("write");
        };

        write(&mut conn, state(Decision::Reject, 3, Label::Red, &["a"]));
        // Dropping parts one at a time keeps the row...
        write(&mut conn, state(Decision::Undecided, 3, Label::Red, &["a"]));
        write(&mut conn, state(Decision::Undecided, 0, Label::Red, &["a"]));
        write(
            &mut conn,
            state(Decision::Undecided, 0, Label::None, &["a"]),
        );
        assert_eq!(load_rows(&conn, folder).expect("load").len(), 1);
        // ...and clearing the last one removes it, with its tag links.
        write(&mut conn, state(Decision::Undecided, 0, Label::None, &[]));
        assert!(load_rows(&conn, folder).expect("load").is_empty());
        assert_eq!(count(&conn, "file_tags"), 0);
    }

    #[test]
    fn orphan_tags_are_pruned_and_shared_tags_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut conn = open_in_memory().expect("db");
        let a = file(dir.path(), "a.jpg", b"1");
        let b = file(dir.path(), "b.jpg", b"22");
        write_changes(
            &mut conn,
            dir.path(),
            &[
                change_with(
                    a.clone(),
                    state(Decision::Undecided, 0, Label::None, &["x", "y"]),
                ),
                change_with(b, state(Decision::Undecided, 0, Label::None, &["Y"])),
            ],
        )
        .expect("write");
        // "Y" and "y" are one tag in the database.
        assert_eq!(count(&conn, "tags"), 2);
        assert_eq!(count(&conn, "file_tags"), 3);

        write_changes(
            &mut conn,
            dir.path(),
            &[change_with(
                a,
                state(Decision::Undecided, 0, Label::None, &["x"]),
            )],
        )
        .expect("write");
        // "y" is still used by b.jpg, "x" by a.jpg.
        assert_eq!(count(&conn, "tags"), 2);

        write_changes(
            &mut conn,
            dir.path(),
            &[change(file(dir.path(), "a.jpg", b"1"), Decision::Undecided)],
        )
        .expect("write");
        assert_eq!(count(&conn, "tags"), 1, "x is orphaned and pruned");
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
        assert_eq!(rows[0].state.decision, Decision::Reject);
    }

    #[test]
    fn failed_write_rolls_back_and_the_session_gets_its_changes_back() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut conn = open_in_memory().expect("db");
        let a = file(dir.path(), "a.jpg", b"1");
        let b = file(dir.path(), "b.jpg", b"22");
        let rows = [&a, &b]
            .iter()
            .map(|path| {
                let meta = std::fs::metadata(path).expect("stat");
                Row::new(
                    crate::FileEntry::from_metadata((*path).clone(), &meta),
                    FileState::default(),
                )
            })
            .collect();
        let mut session = Session::new(dir.path().to_path_buf(), rows);
        session.set_decision(0, Decision::Keep);
        session.add_tag(1, "boom").expect("valid");
        let pending = session.take_pending();

        // Break the tags table so the second change fails after the first was written.
        conn.execute("DROP TABLE file_tags", []).expect("drop");
        assert!(write_changes(&mut conn, dir.path(), &pending).is_err());
        let folder = folder_id(&conn, dir.path()).expect("folder");
        assert!(
            load_rows_without_tags(&conn, folder),
            "the first change was rolled back too"
        );

        session.restore_pending(pending.clone());
        assert_eq!(session.take_pending(), pending, "nothing was lost");
    }

    /// True if the files table has no rows for the folder (`load_rows` needs `file_tags`).
    fn load_rows_without_tags(conn: &Connection, folder: i64) -> bool {
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM files WHERE folder_id = ?1",
                params![folder],
                |r| r.get(0),
            )
            .expect("count");
        n == 0
    }
}
