pub mod load;
pub mod path_codec;
pub mod recent;
mod schema;
pub mod settings;
pub mod store;
pub mod writer;

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use rusqlite::{Connection, ErrorCode};

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const WAL_RETRY_PAUSE: Duration = Duration::from_millis(10);

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("cannot create database folder {path}: {source}")]
    CreateDir {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
}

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

pub fn open_in_memory() -> Result<Connection, DbError> {
    let mut conn = Connection::open_in_memory()?;
    configure(&conn)?;
    schema::migrate(&mut conn)?;
    Ok(conn)
}

fn configure(conn: &Connection) -> Result<(), DbError> {
    conn.busy_timeout(BUSY_TIMEOUT)?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    enable_wal(conn)?;
    Ok(())
}

fn enable_wal(conn: &Connection) -> Result<(), rusqlite::Error> {
    let deadline = Instant::now() + BUSY_TIMEOUT;
    loop {
        match conn.pragma_update(None, "journal_mode", "WAL") {
            Err(err)
                if err.sqlite_error_code() == Some(ErrorCode::DatabaseBusy)
                    && Instant::now() < deadline =>
            {
                thread::sleep(WAL_RETRY_PAUSE);
            }
            result => return result,
        }
    }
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
        assert_eq!(version, 5);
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

    #[test]
    fn opening_waits_for_a_writer_that_holds_the_database_before_wal() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("sortie.db");
        let writer = Connection::open(&path).expect("writer");
        writer
            .execute_batch("BEGIN IMMEDIATE; CREATE TABLE held (x);")
            .expect("hold the write lock");
        let release = thread::spawn(move || {
            thread::sleep(Duration::from_millis(200));
            writer.execute_batch("COMMIT").expect("commit");
        });
        let opened = open(&path).map(drop).map_err(|err| err.to_string());
        release.join().expect("writer thread");
        assert_eq!(opened, Ok(()));
    }

    #[test]
    fn concurrent_first_opens_of_a_fresh_database_all_succeed() {
        const ROUNDS: usize = 50;
        const OPENERS: usize = 16;
        let dir = tempfile::tempdir().expect("tempdir");
        for round in 0..ROUNDS {
            let path = dir.path().join(round.to_string()).join("sortie.db");
            let barrier = std::sync::Barrier::new(OPENERS);
            let failures: Vec<String> = std::thread::scope(|scope| {
                let openers: Vec<_> = (0..OPENERS)
                    .map(|_| {
                        scope.spawn(|| {
                            barrier.wait();
                            open(&path).map(drop).map_err(|err| err.to_string())
                        })
                    })
                    .collect();
                openers
                    .into_iter()
                    .filter_map(|opener| opener.join().expect("opener").err())
                    .collect()
            });
            assert_eq!(failures, Vec::<String>::new(), "round {round}");
        }
    }
}
