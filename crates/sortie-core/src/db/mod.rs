//! The session database: decisions remembered per folder, in SQLite.
//!
//! Each caller opens its own connection (`open`). Connections are cheap, and WAL mode lets
//! them coexist, so no connection is shared between threads.

pub mod load;
pub mod path_codec;
mod schema;
pub mod store;
pub mod writer;

use std::path::Path;

use rusqlite::Connection;

/// Errors from the session database.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// SQLite returned an error.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// The folder for the database file could not be created.
    #[error("cannot create database folder {path}: {source}")]
    CreateDir {
        /// The folder that could not be created.
        path: std::path::PathBuf,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
}

/// Opens (or creates) the database file, enables WAL, and migrates the schema.
pub fn open(path: &Path) -> Result<Connection, DbError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| DbError::CreateDir {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let mut conn = Connection::open(path)?;
    configure(&conn)?;
    schema::migrate(&mut conn)?;
    Ok(conn)
}

/// Opens a throwaway database in memory, for tests.
pub fn open_in_memory() -> Result<Connection, DbError> {
    let mut conn = Connection::open_in_memory()?;
    configure(&conn)?;
    schema::migrate(&mut conn)?;
    Ok(conn)
}

fn configure(conn: &Connection) -> Result<(), DbError> {
    // Wait up to 5 s if another connection holds the write lock, rather than failing at once.
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    // WAL lets the UI thread's reads and the background writer run side by side.
    conn.pragma_update(None, "journal_mode", "WAL")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_is_idempotent_and_sets_version() {
        let mut conn = open_in_memory().expect("db");
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("version");
        assert_eq!(version, 2);
        schema::migrate(&mut conn).expect("second migrate is a no-op");
    }

    #[test]
    fn file_database_is_created_in_a_new_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("nested").join("sortie.db");
        let conn = open(&path).expect("open");
        let mode: String = conn
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .expect("mode");
        assert_eq!(mode, "wal");
        assert!(path.exists());
    }
}
