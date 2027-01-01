use rusqlite::{Connection, TransactionBehavior, params};

use super::DbError;
use crate::settings::{Setting, Settings};

pub fn load_settings(conn: &Connection) -> Result<Settings, DbError> {
    let mut settings = Settings::default();
    let mut statement = conn.prepare("SELECT key, value FROM settings")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let (Ok(key), Ok(value)) = (row.get_ref(0)?.as_str(), row.get_ref(1)?.as_str()) else {
            continue;
        };
        if let Some(setting) = Setting::from_stored(key, value) {
            settings.apply(&setting);
        }
    }
    Ok(settings)
}

pub fn save_settings(conn: &mut Connection, changed: &[Setting]) -> Result<(), DbError> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for setting in changed {
        tx.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![setting.key(), setting.value()],
        )?;
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open, open_in_memory};
    use crate::settings::ThemeChoice;

    fn with_theme(theme: ThemeChoice) -> Settings {
        Settings { theme }
    }

    fn stored(conn: &Connection, key: &str) -> Option<String> {
        conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .ok()
    }

    #[test]
    fn a_new_database_gives_the_defaults() {
        let conn = open_in_memory().expect("db");
        assert_eq!(load_settings(&conn).expect("load"), Settings::default());
    }

    #[test]
    fn a_saved_setting_is_there_after_reopening() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("sortie.db");
        for theme in [ThemeChoice::Dark, ThemeChoice::Light] {
            let mut conn = open(&path).expect("open");
            save_settings(&mut conn, &[Setting::Theme(theme)]).expect("save");
            drop(conn);
            let conn = open(&path).expect("reopen");
            assert_eq!(load_settings(&conn).expect("load"), with_theme(theme));
        }
    }

    #[test]
    fn unreadable_rows_do_not_hide_the_valid_ones() {
        let conn = open_in_memory().expect("db");
        conn.execute_batch(
            "INSERT INTO settings (key, value) VALUES
                 ('a-from-the-future', 'x'),
                 ('b-bytes', x'ff'),
                 ('theme', 'dark'),
                 ('z-from-the-future', 'y');",
        )
        .expect("rows");
        assert_eq!(
            load_settings(&conn).expect("load"),
            with_theme(ThemeChoice::Dark)
        );
    }

    #[test]
    fn an_invalid_value_falls_back_to_the_default() {
        for value in ["'purple'", "''", "x'ff'"] {
            let conn = open_in_memory().expect("db");
            conn.execute_batch(&format!(
                "INSERT INTO settings (key, value) VALUES ('theme', {value});"
            ))
            .expect("row");
            assert_eq!(load_settings(&conn).expect("load"), Settings::default());
        }
    }

    #[test]
    fn two_connections_keep_the_last_change_and_leave_other_settings_alone() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("sortie.db");
        let mut first = open(&path).expect("first");
        let mut second = open(&path).expect("second");
        first
            .execute(
                "INSERT INTO settings (key, value) VALUES ('other', 'kept')",
                [],
            )
            .expect("other setting");
        save_settings(&mut first, &[Setting::Theme(ThemeChoice::Light)]).expect("first save");
        save_settings(&mut second, &[Setting::Theme(ThemeChoice::Dark)]).expect("second save");
        assert_eq!(
            load_settings(&first).expect("load"),
            with_theme(ThemeChoice::Dark)
        );
        assert_eq!(stored(&first, "other").as_deref(), Some("kept"));
    }
}
