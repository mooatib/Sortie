use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::{Connection, params};

use super::DbError;
use super::path_codec::decode_path;
use super::store::folder_id;
use crate::file_entry::mtime_ns_of;

pub const MAX_RECENT_FOLDERS: usize = 10;

pub fn record_opened(conn: &Connection, folder: &Path, opened: SystemTime) -> Result<(), DbError> {
    let id = folder_id(conn, folder)?;
    conn.execute(
        "UPDATE folders SET opened_ns = ?1 WHERE id = ?2",
        params![mtime_ns_of(Some(opened)), id],
    )?;
    Ok(())
}

pub fn recent_folders(conn: &Connection, current: Option<&Path>) -> Result<Vec<PathBuf>, DbError> {
    let mut statement =
        conn.prepare("SELECT root_path FROM folders ORDER BY opened_ns DESC, id DESC")?;
    let stored = statement
        .query_map([], |row| row.get::<_, Vec<u8>>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(stored
        .iter()
        .map(|bytes| decode_path(bytes))
        .filter(|folder| Some(folder.as_path()) != current && folder.is_dir())
        .take(MAX_RECENT_FOLDERS)
        .collect())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::db::open_in_memory;

    fn subfolder(parent: &Path, name: &str) -> PathBuf {
        let folder = parent.join(name);
        std::fs::create_dir(&folder).expect("create folder");
        folder
    }

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn latest_opened_comes_first_and_reopening_moves_a_folder_up() {
        let dir = tempfile::tempdir().expect("tempdir");
        let conn = open_in_memory().expect("db");
        let a = subfolder(dir.path(), "a");
        let b = subfolder(dir.path(), "b");
        record_opened(&conn, &a, at(1)).expect("record a");
        record_opened(&conn, &b, at(2)).expect("record b");
        assert_eq!(
            recent_folders(&conn, None).expect("recent"),
            vec![b.clone(), a.clone()]
        );
        record_opened(&conn, &a, at(3)).expect("reopen a");
        assert_eq!(recent_folders(&conn, None).expect("recent"), vec![a, b]);
    }

    #[test]
    fn current_and_missing_folders_are_left_out() {
        let dir = tempfile::tempdir().expect("tempdir");
        let conn = open_in_memory().expect("db");
        let current = subfolder(dir.path(), "current");
        let other = subfolder(dir.path(), "other");
        let missing = dir.path().join("missing");
        for (secs, folder) in [(1, &other), (2, &missing), (3, &current)] {
            record_opened(&conn, folder, at(secs)).expect("record");
        }
        assert_eq!(
            recent_folders(&conn, Some(&current)).expect("recent"),
            vec![other]
        );
    }

    #[test]
    fn folders_known_before_dates_were_stored_come_last() {
        let dir = tempfile::tempdir().expect("tempdir");
        let conn = open_in_memory().expect("db");
        let dated = subfolder(dir.path(), "dated");
        let undated = subfolder(dir.path(), "undated");
        record_opened(&conn, &dated, at(1)).expect("record");
        folder_id(&conn, &undated).expect("known folder");
        assert_eq!(
            recent_folders(&conn, None).expect("recent"),
            vec![dated, undated]
        );
    }

    #[test]
    fn list_stops_at_the_limit() {
        let dir = tempfile::tempdir().expect("tempdir");
        let conn = open_in_memory().expect("db");
        for secs in 0..12 {
            let folder = subfolder(dir.path(), &secs.to_string());
            record_opened(&conn, &folder, at(secs)).expect("record");
        }
        let recent = recent_folders(&conn, None).expect("recent");
        assert_eq!(recent.len(), MAX_RECENT_FOLDERS);
        assert_eq!(recent[0], dir.path().join("11"));
    }
}
