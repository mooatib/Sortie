//! Low-level reads and updates on the `folders` and `files` tables.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};

use super::DbError;
use super::path_codec::{decode_path, encode_path};
use crate::decision::Decision;
use crate::hash::QuickHash;
use crate::session::FileState;
use crate::tags::{Label, Rating, TagSet};

/// A stored file state, as read from the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRow {
    /// Primary key, used to update the row when the file is re-linked.
    pub id: i64,
    /// Path relative to the folder root.
    pub rel_path: PathBuf,
    /// Size when the decision was saved.
    pub size: u64,
    /// Modification time when the decision was saved.
    pub mtime_ns: i64,
    /// Quick fingerprint, if one was computed when saving.
    pub quick_hash: Option<QuickHash>,
    /// The saved decision, rating, label and tags.
    pub state: FileState,
}

/// Returns the id of the folder row for `root`, creating the row if needed.
pub fn folder_id(conn: &Connection, root: &Path) -> Result<i64, DbError> {
    let bytes = encode_path(root);
    conn.execute(
        "INSERT INTO folders (root_path) VALUES (?1) ON CONFLICT(root_path) DO NOTHING",
        params![bytes],
    )?;
    let id = conn.query_row(
        "SELECT id FROM folders WHERE root_path = ?1",
        params![bytes],
        |row| row.get(0),
    )?;
    Ok(id)
}

/// Every stored file state for one folder, with its tags.
pub fn load_rows(conn: &Connection, folder_id: i64) -> Result<Vec<StoredRow>, DbError> {
    let mut tags_by_file = load_file_tags(conn, folder_id)?;
    let mut statement = conn.prepare(
        "SELECT id, rel_path, size, mtime_ns, quick_hash, decision, rating, label
         FROM files WHERE folder_id = ?1",
    )?;
    let rows = statement.query_map(params![folder_id], |row| {
        let id: i64 = row.get(0)?;
        let rel: Vec<u8> = row.get(1)?;
        let size: i64 = row.get(2)?;
        let hash: Option<Vec<u8>> = row.get(4)?;
        let decision: i64 = row.get(5)?;
        let rating: i64 = row.get(6)?;
        let label: i64 = row.get(7)?;
        Ok(StoredRow {
            id,
            rel_path: decode_path(&rel),
            size: u64::try_from(size).unwrap_or(0),
            mtime_ns: row.get(3)?,
            quick_hash: hash.and_then(|bytes| <QuickHash>::try_from(bytes.as_slice()).ok()),
            state: FileState {
                decision: Decision::from_db(decision),
                rating: Rating::from_db(rating),
                label: Label::from_db(label),
                // Each file's tags are moved out of the map, not cloned: a file has one row.
                tags: TagSet::from_names(tags_by_file.remove(&id).unwrap_or_default()),
            },
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// Tag names per file id, for the files of one folder.
fn load_file_tags(conn: &Connection, folder_id: i64) -> Result<HashMap<i64, Vec<String>>, DbError> {
    let mut statement = conn.prepare(
        "SELECT ft.file_id, t.name FROM file_tags ft
         JOIN tags t ON t.id = ft.tag_id
         JOIN files f ON f.id = ft.file_id
         WHERE f.folder_id = ?1",
    )?;
    let pairs = statement.query_map(params![folder_id], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut map: HashMap<i64, Vec<String>> = HashMap::new();
    for pair in pairs {
        let (file_id, name) = pair?;
        map.entry(file_id).or_default().push(name);
    }
    Ok(map)
}

/// Every distinct tag name used by files of one folder, for autocomplete.
pub fn load_tag_names(conn: &Connection, folder_id: i64) -> Result<Vec<String>, DbError> {
    let mut statement = conn.prepare(
        "SELECT DISTINCT t.name FROM tags t
         JOIN file_tags ft ON ft.tag_id = t.id
         JOIN files f ON f.id = ft.file_id
         WHERE f.folder_id = ?1 ORDER BY t.name",
    )?;
    let names = statement.query_map(params![folder_id], |row| row.get(0))?;
    Ok(names.collect::<Result<Vec<_>, _>>()?)
}

/// Points an existing row at a file's new location after it was moved or renamed.
pub fn relocate(
    conn: &Connection,
    row_id: i64,
    rel_path: &Path,
    size: u64,
    mtime_ns: i64,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE files SET rel_path = ?1, size = ?2, mtime_ns = ?3 WHERE id = ?4",
        params![
            encode_path(rel_path),
            i64::try_from(size).unwrap_or(i64::MAX),
            mtime_ns,
            row_id
        ],
    )?;
    Ok(())
}
