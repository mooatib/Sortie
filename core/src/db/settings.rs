use rusqlite::{Connection, TransactionBehavior, params};

use super::DbError;
use crate::settings::{Setting, Settings};

pub fn load_settings(conn: &Connection) -> Result<Settings, DbError> {
    let mut saved = Vec::new();
    let mut statement = conn.prepare("SELECT key, value FROM settings")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let (Ok(key), Ok(value)) = (row.get_ref(0)?.as_str(), row.get_ref(1)?.as_str()) else {
            continue;
        };
        saved.extend(Setting::from_stored(key, value));
    }
    Ok(Settings::from_saved(saved))
}

pub fn save_settings(conn: &mut Connection, changed: &[Setting]) -> Result<(), DbError> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for setting in changed {
        match setting.value() {
            Some(value) => tx.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                params![setting.key(), value],
            )?,
            None => tx.execute(
                "DELETE FROM settings WHERE key = ?1",
                params![setting.key()],
            )?,
        };
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open, open_in_memory};
    use crate::settings::ThemeChoice;
    use crate::shortcuts::{Key, Shortcut, ShortcutChange, Shortcuts};

    fn with_theme(theme: ThemeChoice) -> Settings {
        Settings {
            theme,
            ..Settings::default()
        }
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

    fn shortcut(shortcut: Shortcut, text: &str) -> Setting {
        Setting::Shortcut(ShortcutChange {
            shortcut,
            key: Key::parse(text),
        })
    }

    #[test]
    fn a_changed_shortcut_is_one_row_and_its_reset_deletes_it() {
        let mut conn = open_in_memory().expect("db");
        save_settings(
            &mut conn,
            &[
                Setting::Theme(ThemeChoice::Dark),
                shortcut(Shortcut::MarkKeep, "secondary-k"),
            ],
        )
        .expect("save");
        assert_eq!(
            stored(&conn, "shortcut.keep").as_deref(),
            Some("secondary-k")
        );
        let loaded = load_settings(&conn).expect("load").shortcuts;
        assert_eq!(
            loaded.key(Shortcut::MarkKeep),
            Key::parse("secondary-k").as_ref()
        );

        save_settings(&mut conn, &[shortcut(Shortcut::MarkKeep, "p")]).expect("reset");
        assert_eq!(stored(&conn, "shortcut.keep"), None);
        assert_eq!(stored(&conn, "theme").as_deref(), Some("dark"));
    }

    #[test]
    fn invalid_shortcuts_keep_their_default_and_other_settings_load() {
        let conn = open_in_memory().expect("db");
        conn.execute_batch(
            "INSERT INTO settings (key, value) VALUES
                 ('shortcut.keep', 'banana'),
                 ('shortcut.reject', x'ff'),
                 ('shortcut.open-folder', 'secondary-v'),
                 ('shortcut.from-the-future', 'k'),
                 ('theme', 'dark');",
        )
        .expect("rows");
        let settings = load_settings(&conn).expect("load");
        assert_eq!(settings.theme, ThemeChoice::Dark);
        assert_eq!(settings.shortcuts, Shortcuts::default());
    }
}
