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

/// Version 2: rating, colour label and tags. A files row now exists while any of decision,
/// rating, label or tags is not at its default (0 / none / empty). `ALTER TABLE ... ADD COLUMN`
/// with a constant default keeps every existing row, so V1 databases migrate losslessly.
/// Tag names are unique ignoring ASCII case (SQLite's NOCASE); the session handles the rest of
/// Unicode case folding.
const V2: &str = "
ALTER TABLE files ADD COLUMN rating INTEGER NOT NULL DEFAULT 0;
ALTER TABLE files ADD COLUMN label INTEGER NOT NULL DEFAULT 0;
CREATE TABLE tags (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);
CREATE TABLE file_tags (
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    tag_id  INTEGER NOT NULL REFERENCES tags(id),
    PRIMARY KEY (file_id, tag_id)
);
CREATE INDEX file_tags_by_tag ON file_tags (tag_id);
";

/// Migrations in order. Entry `n` takes the schema from version `n` to `n + 1`.
const MIGRATIONS: [&str; 2] = [V1, V2];

/// Brings the schema up to date. Runs each migration in its own transaction, so a failed one
/// leaves the database at the previous version.
pub fn migrate(conn: &mut Connection) -> Result<(), DbError> {
    for (index, sql) in MIGRATIONS.iter().enumerate() {
        // IMMEDIATE takes the write lock first, then we read the version inside it, so two
        // connections opening an old file at once cannot both run the same migration.
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if usize::try_from(version).unwrap_or(0) > index {
            continue;
        }
        tx.execute_batch(sql)?;
        tx.pragma_update(
            None,
            "user_version",
            i64::try_from(index + 1).unwrap_or(i64::MAX),
        )?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(conn: &Connection) -> i64 {
        conn.query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("version")
    }

    /// A database exactly as the V1 release left it, with two decided files.
    fn v1_database() -> Connection {
        let mut conn = Connection::open_in_memory().expect("open");
        conn.pragma_update(None, "foreign_keys", "ON").expect("fk");
        let tx = conn.transaction().expect("tx");
        tx.execute_batch(V1).expect("v1");
        tx.pragma_update(None, "user_version", 1).expect("version");
        tx.execute(
            "INSERT INTO folders (id, root_path) VALUES (1, x'2f72')",
            [],
        )
        .expect("folder");
        for (id, name, decision) in [(1, "a.jpg", 1), (2, "b.jpg", 2)] {
            tx.execute(
                "INSERT INTO files (id, folder_id, rel_path, size, mtime_ns, quick_hash, decision)
                 VALUES (?1, 1, ?2, 10, 20, x'aa', ?3)",
                rusqlite::params![id, name.as_bytes(), decision],
            )
            .expect("file");
        }
        tx.commit().expect("commit");
        conn
    }

    #[test]
    fn v1_database_migrates_losslessly() {
        let mut conn = v1_database();
        migrate(&mut conn).expect("migrate");
        assert_eq!(version(&conn), 2);
        let rows: Vec<(i64, i64, i64, i64, i64, Vec<u8>)> = conn
            .prepare("SELECT id, decision, rating, label, size, quick_hash FROM files ORDER BY id")
            .expect("prepare")
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("rows");
        assert_eq!(
            rows,
            vec![(1, 1, 0, 0, 10, vec![0xaa]), (2, 2, 0, 0, 10, vec![0xaa])]
        );
        // The new tables work against the old rows.
        conn.execute("INSERT INTO tags (name) VALUES ('Sky')", [])
            .expect("tag");
        conn.execute("INSERT INTO file_tags (file_id, tag_id) VALUES (1, 1)", [])
            .expect("link");
    }

    #[test]
    fn migrating_twice_changes_nothing() {
        let mut conn = v1_database();
        migrate(&mut conn).expect("first");
        migrate(&mut conn).expect("second");
        assert_eq!(version(&conn), 2);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
            .expect("count");
        assert_eq!(count, 2);
    }

    #[test]
    fn failed_migration_rolls_back_and_keeps_the_old_version() {
        let mut conn = v1_database();
        // A table with the name V2 wants to create makes the migration fail half way.
        conn.execute("CREATE TABLE file_tags (x)", [])
            .expect("block");
        assert!(migrate(&mut conn).is_err());
        assert_eq!(version(&conn), 1);
        let has_rating = conn.prepare("SELECT rating FROM files").is_ok();
        assert!(!has_rating, "the ALTER TABLE was rolled back");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
            .expect("count");
        assert_eq!(count, 2, "decisions are intact");
    }

    #[test]
    fn tag_names_are_unique_ignoring_ascii_case() {
        let mut conn = v1_database();
        migrate(&mut conn).expect("migrate");
        conn.execute("INSERT INTO tags (name) VALUES ('Sky')", [])
            .expect("first");
        assert!(
            conn.execute("INSERT INTO tags (name) VALUES ('sky')", [])
                .is_err()
        );
    }
}
