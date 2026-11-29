//! Schema and migrations, versioned with `PRAGMA user_version`.

use rusqlite::Connection;

use super::DbError;

/// Version 1: one row per folder, and one row per file that has a Keep or Reject decision.
/// Files with no decision have no row.
const V1: &str = "
CREATE TABLE folders (
    id        INTEGER PRIMARY KEY,
    root_path BLOB NOT NULL UNIQUE
);
CREATE TABLE files (
    id         INTEGER PRIMARY KEY,
    folder_id  INTEGER NOT NULL REFERENCES folders(id),
    rel_path   BLOB NOT NULL,
    size       INTEGER NOT NULL,
    mtime_ns   INTEGER NOT NULL,
    quick_hash BLOB,
    decision   INTEGER NOT NULL,
    UNIQUE (folder_id, rel_path)
);
";

/// Brings the schema up to date. Runs each migration in its own transaction.
pub fn migrate(conn: &mut Connection) -> Result<(), DbError> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version < 1 {
        let tx = conn.transaction()?;
        tx.execute_batch(V1)?;
        tx.pragma_update(None, "user_version", 1)?;
        tx.commit()?;
    }
    Ok(())
}
