use rusqlite::Connection;

use super::DbError;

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

const V3: &str = "
CREATE TABLE runs (
    id         INTEGER PRIMARY KEY,
    kind       TEXT NOT NULL,
    created_ns INTEGER NOT NULL,
    state      TEXT NOT NULL
);
CREATE TABLE journal_ops (
    id          INTEGER PRIMARY KEY,
    run_id      INTEGER NOT NULL REFERENCES runs(id),
    seq         INTEGER NOT NULL,
    kind        TEXT NOT NULL,
    source      BLOB,
    destination BLOB NOT NULL,
    state       TEXT NOT NULL,
    size        INTEGER,
    hash        BLOB,
    error       TEXT,
    UNIQUE (run_id, seq)
);
CREATE INDEX journal_ops_by_state ON journal_ops (state);
";

const V4: &str = "
ALTER TABLE folders ADD COLUMN opened_ns INTEGER;
";

const V5: &str = "
CREATE TABLE settings (
    key   TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
);
";

const MIGRATIONS: [&str; 5] = [V1, V2, V3, V4, V5];

pub fn migrate(conn: &mut Connection) -> Result<(), DbError> {
    for (index, sql) in MIGRATIONS.iter().enumerate() {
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
        assert_eq!(version(&conn), 5);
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
        assert_eq!(version(&conn), 5);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
            .expect("count");
        assert_eq!(count, 2);
    }

    #[test]
    fn failed_migration_rolls_back_and_keeps_the_old_version() {
        let mut conn = v1_database();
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
    fn v2_database_migrates_and_keeps_its_rows() {
        let mut conn = v1_database();
        conn.execute_batch(V2).expect("v2");
        conn.pragma_update(None, "user_version", 2)
            .expect("version");
        conn.execute("INSERT INTO tags (name) VALUES ('Sky')", [])
            .expect("tag");
        migrate(&mut conn).expect("migrate");
        assert_eq!(version(&conn), 5);
        let files: i64 = conn
            .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
            .expect("files");
        let tags: i64 = conn
            .query_row("SELECT COUNT(*) FROM tags", [], |r| r.get(0))
            .expect("tags");
        assert_eq!((files, tags), (2, 1));
        conn.execute(
            "INSERT INTO runs (kind, created_ns, state) VALUES ('copy', 1, 'running')",
            [],
        )
        .expect("run");
        conn.execute(
            "INSERT INTO journal_ops (run_id, seq, kind, destination, state)
             VALUES (1, 0, 'copy', x'61', 'planned')",
            [],
        )
        .expect("op");
    }

    #[test]
    fn v3_database_migrates_and_keeps_its_folders() {
        let mut conn = v1_database();
        conn.execute_batch(V2).expect("v2");
        conn.execute_batch(V3).expect("v3");
        conn.pragma_update(None, "user_version", 3)
            .expect("version");
        migrate(&mut conn).expect("migrate");
        assert_eq!(version(&conn), 5);
        let folder: (Vec<u8>, Option<i64>) = conn
            .query_row("SELECT root_path, opened_ns FROM folders", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .expect("folder");
        assert_eq!(folder, (b"/r".to_vec(), None));
    }

    #[test]
    fn v4_database_migrates_and_keeps_decisions_tags_and_journal() {
        let mut conn = v1_database();
        for sql in [V2, V3, V4] {
            conn.execute_batch(sql).expect("older schema");
        }
        conn.pragma_update(None, "user_version", 4)
            .expect("version");
        conn.execute_batch(
            "INSERT INTO tags (name) VALUES ('Sky');
             INSERT INTO file_tags (file_id, tag_id) VALUES (1, 1);
             INSERT INTO runs (kind, created_ns, state) VALUES ('move', 1, 'done');
             INSERT INTO journal_ops (run_id, seq, kind, source, destination, state)
             VALUES (1, 0, 'move', x'61', x'62', 'done');",
        )
        .expect("rows");
        migrate(&mut conn).expect("migrate");
        assert_eq!(version(&conn), 5);
        let decisions: Vec<i64> = conn
            .prepare("SELECT decision FROM files ORDER BY id")
            .expect("prepare")
            .query_map([], |row| row.get(0))
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("decisions");
        assert_eq!(decisions, vec![1, 2]);
        let tag: String = conn
            .query_row(
                "SELECT name FROM tags JOIN file_tags ON tag_id = tags.id WHERE file_id = 1",
                [],
                |row| row.get(0),
            )
            .expect("tag");
        assert_eq!(tag, "Sky");
        let op: (Vec<u8>, Vec<u8>, String) = conn
            .query_row(
                "SELECT source, destination, journal_ops.state
                 FROM journal_ops JOIN runs ON run_id = runs.id",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("op");
        assert_eq!(op, (b"a".to_vec(), b"b".to_vec(), "done".to_string()));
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
