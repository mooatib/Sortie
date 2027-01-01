use std::fs;

use gpui::{Entity, TestAppContext, VisualTestContext};
use sortie_core::db;
use sortie_core::db::settings::{load_settings, save_settings};
use sortie_core::{Setting, ThemeChoice};

use super::{Fixture, open_window, settle};
use crate::SortieWindow;
use crate::actions::ToggleTheme;
use crate::theme::Mode;

fn mode(vcx: &mut VisualTestContext) -> Mode {
    vcx.update(|_, cx| Mode::current(cx))
}

fn saved_theme(fx: &Fixture) -> ThemeChoice {
    let conn = db::open(&fx.db).expect("open");
    load_settings(&conn).expect("load").theme
}

fn store_theme(fx: &Fixture, theme: ThemeChoice) {
    let mut conn = db::open(&fx.db).expect("open");
    save_settings(&mut conn, &[Setting::Theme(theme)]).expect("save");
}

fn notice(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> Option<String> {
    view.read_with(vcx, |this, _| this.storage_notice().map(str::to_string))
}

#[gpui::test]
fn the_chosen_theme_is_kept_after_a_restart(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (_, vcx) = open_window(cx, &fx);
    settle(vcx);
    let device = mode(vcx);
    vcx.dispatch_action(ToggleTheme);
    settle(vcx);
    assert_eq!(mode(vcx), device.toggled());

    let (_, vcx) = open_window(cx, &fx);
    settle(vcx);
    assert_eq!(mode(vcx), device.toggled());
}

#[gpui::test]
fn quick_changes_save_the_last_one(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (_, vcx) = open_window(cx, &fx);
    settle(vcx);
    vcx.update(|window, cx| {
        for _ in 0..2 {
            window.dispatch_action(Box::new(ToggleTheme), cx);
        }
    });
    settle(vcx);
    let shown = mode(vcx);
    assert_eq!(saved_theme(&fx), shown.as_choice());
}

#[gpui::test]
fn a_theme_changed_before_the_settings_are_loaded_is_kept(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (_, vcx) = open_window(cx, &fx);
    let device = mode(vcx);
    store_theme(&fx, device.as_choice());

    let db = fx.db.clone();
    let (_, vcx) = cx.add_window_view(|window, cx| {
        let mut view = SortieWindow::new(window, cx, Some(db), None);
        view.toggle_theme(cx);
        view
    });
    settle(vcx);
    assert_eq!(mode(vcx), device.toggled());
    assert_eq!(saved_theme(&fx), device.toggled().as_choice());
}

#[gpui::test]
fn an_invalid_saved_theme_starts_with_the_device_theme(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (_, vcx) = open_window(cx, &fx);
    settle(vcx);
    let device = mode(vcx);
    db::open(&fx.db)
        .expect("open")
        .execute(
            "INSERT INTO settings (key, value) VALUES ('theme', 'purple')",
            [],
        )
        .expect("invalid theme");

    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    assert_eq!(mode(vcx), device);
    assert_eq!(notice(&view, vcx), None);
}

#[gpui::test]
fn a_failed_save_shows_a_notice_and_the_next_change_saves(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    let device = mode(vcx);
    let conn = db::open(&fx.db).expect("open");
    conn.execute_batch("ALTER TABLE settings RENAME TO hidden")
        .expect("break saving");

    vcx.dispatch_action(ToggleTheme);
    settle(vcx);
    assert_eq!(mode(vcx), device.toggled(), "the theme still changes");
    let shown = notice(&view, vcx).expect("notice");
    assert!(shown.starts_with("Could not save settings"), "{shown}");

    conn.execute_batch("ALTER TABLE hidden RENAME TO settings")
        .expect("repair saving");
    vcx.dispatch_action(ToggleTheme);
    settle(vcx);
    assert_eq!(saved_theme(&fx), device.as_choice());
    assert_eq!(notice(&view, vcx), None, "a later save clears the notice");
}

#[gpui::test]
fn a_folder_scan_does_not_hide_a_failed_save(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    db::open(&fx.db)
        .expect("open")
        .execute_batch("ALTER TABLE settings RENAME TO hidden")
        .expect("break saving");
    vcx.dispatch_action(ToggleTheme);
    settle(vcx);
    let folder = fx.photos.clone();
    view.update(vcx, |this, cx| this.open_path(folder, cx));
    settle(vcx);
    assert!(notice(&view, vcx).is_some());
}

#[gpui::test]
fn quitting_during_a_save_keeps_the_last_choice(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    let device = mode(vcx);
    view.update(vcx, |this, cx| {
        this.toggle_theme(cx);
        this.toggle_theme(cx);
    });
    vcx.cx.quit();
    assert_eq!(saved_theme(&fx), device.as_choice());
}

#[gpui::test]
fn without_a_data_folder_the_notice_stays_after_a_scan(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let folder = fx.photos.clone();
    let (view, vcx) = cx.add_window_view(|window, cx| {
        let mut view = SortieWindow::new(window, cx, None, None);
        view.open_path(folder, cx);
        view.toggle_theme(cx);
        view
    });
    settle(vcx);
    let shown = notice(&view, vcx).expect("notice");
    assert!(shown.starts_with("No data folder found"), "{shown}");
}

#[gpui::test]
fn a_database_that_cannot_be_opened_leaves_the_theme_usable(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    fs::create_dir_all(&fx.db).expect("folder in the way of the database");
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    let device = mode(vcx);
    let at_launch = notice(&view, vcx).expect("load notice");
    assert!(
        at_launch.starts_with("Settings could not be loaded"),
        "{at_launch}"
    );
    vcx.dispatch_action(ToggleTheme);
    settle(vcx);
    assert_eq!(mode(vcx), device.toggled());
    let shown = notice(&view, vcx).expect("save notice");
    assert!(shown.starts_with("Could not save settings"), "{shown}");
}

#[gpui::test]
fn a_second_window_does_not_undo_the_theme_saved_by_the_first(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (first, vcx) = open_window(cx, &fx);
    settle(vcx);
    let (second, vcx) = open_window(cx, &fx);
    settle(vcx);

    first.update(vcx, |this, cx| this.toggle_theme(cx));
    settle(vcx);
    let chosen_first = mode(vcx).as_choice();
    second.update(vcx, |this, cx| this.set_rating(3, cx));
    settle(vcx);
    assert_eq!(saved_theme(&fx), chosen_first);

    second.update(vcx, |this, cx| this.toggle_theme(cx));
    settle(vcx);
    let chosen_last = mode(vcx).as_choice();
    assert_ne!(chosen_last, chosen_first);
    assert_eq!(saved_theme(&fx), chosen_last);
}
