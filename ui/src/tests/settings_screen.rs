use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, WindowAppearance};
use sortie_core::ThemeChoice;
use sortie_core::db;
use sortie_core::db::settings::load_settings;

use super::{Fixture, open_window, settle};
use crate::SortieWindow;
use crate::i18n::Language;
use crate::theme::Mode;

fn click(vcx: &mut VisualTestContext, selector: &'static str) {
    let bounds = vcx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is laid out"));
    vcx.simulate_click(bounds.center(), Modifiers::none());
    settle(vcx);
}

fn press(vcx: &mut VisualTestContext, keys: &str) {
    vcx.simulate_keystrokes(keys);
    settle(vcx);
}

fn is_open(vcx: &mut VisualTestContext) -> bool {
    vcx.debug_bounds("settings-screen").is_some()
}

fn mode(vcx: &mut VisualTestContext) -> Mode {
    vcx.update(|_, cx| Mode::current(cx))
}

fn choice(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> ThemeChoice {
    view.read_with(vcx, |this, _| this.theme_choice())
}

fn saved(fx: &Fixture) -> ThemeChoice {
    let conn = db::open(&fx.db).expect("open");
    load_settings(&conn).expect("load").theme
}

fn position(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> Option<usize> {
    view.read_with(vcx, |this, cx| this.list().read(cx).position())
}

fn system_turns_dark(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) {
    view.update(vcx, |this, cx| {
        this.system_appearance_changed(WindowAppearance::Dark, cx);
    });
    settle(vcx);
}

#[gpui::test]
fn arrows_choose_and_save_each_theme(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    system_turns_dark(&view, vcx);
    press(vcx, "secondary-,");
    assert!(is_open(vcx));
    for (key, expected, shown) in [
        ("left", ThemeChoice::Device, Mode::Dark),
        ("right", ThemeChoice::Light, Mode::Light),
        ("right", ThemeChoice::Dark, Mode::Dark),
        ("right", ThemeChoice::Dark, Mode::Dark),
        ("left", ThemeChoice::Light, Mode::Light),
        ("left", ThemeChoice::Device, Mode::Dark),
    ] {
        press(vcx, key);
        assert_eq!(choice(&view, vcx), expected);
        assert_eq!(saved(&fx), expected);
        assert_eq!(mode(vcx), shown, "{expected:?}");
    }
}

#[gpui::test]
fn clicks_open_choose_and_close_in_both_languages(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    for language in [Language::En, Language::Fr] {
        vcx.update(|window, cx| {
            cx.set_global(language);
            window.refresh();
        });
        click(vcx, "open-settings");
        for (selector, expected) in [
            ("theme-dark", ThemeChoice::Dark),
            ("theme-light", ThemeChoice::Light),
            ("theme-device", ThemeChoice::Device),
        ] {
            click(vcx, selector);
            assert_eq!(choice(&view, vcx), expected);
            assert_eq!(saved(&fx), expected);
        }
        press(vcx, "right");
        assert_eq!(choice(&view, vcx), ThemeChoice::Light, "arrows still work");
        click(vcx, "settings-close");
        assert!(!is_open(vcx));
    }
}

#[gpui::test]
fn the_button_is_there_without_a_folder(cx: &mut TestAppContext) {
    let (_, vcx) = cx.add_window_view(|window, cx| SortieWindow::new(window, cx, None, None));
    settle(vcx);
    click(vcx, "open-settings");
    assert!(is_open(vcx));
    assert!(vcx.debug_bounds("settings-notice").is_some());
}

#[gpui::test]
fn the_theme_shortcut_works_on_the_screen(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    press(vcx, "secondary-, secondary-t");
    assert!(is_open(vcx));
    assert_eq!(mode(vcx), Mode::Dark);
    assert_eq!(choice(&view, vcx), ThemeChoice::Dark);
    press(vcx, "secondary-t");
    assert_eq!(saved(&fx), ThemeChoice::Light);
}

#[gpui::test]
fn other_shortcuts_wait_until_the_screen_closes(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg", "c.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    let before = position(&view, vcx);
    press(vcx, "secondary-,");
    press(
        vcx,
        "down p x 3 6 g o ? secondary-e secondary-o secondary-a",
    );
    assert!(is_open(vcx));
    assert_eq!(position(&view, vcx), before);
    assert!(!vcx.did_prompt_for_paths());
    view.read_with(vcx, |this, cx| {
        assert!(!this.shortcut_help);
        assert!(this.process.is_none());
        assert!(this.folder_menu().is_none());
        let counters = this.list().read(cx).session().counters();
        assert_eq!(counters.undecided, counters.total);
    });

    press(vcx, "escape");
    assert!(!is_open(vcx));
    press(vcx, "down");
    assert_ne!(position(&view, vcx), before);
}

#[gpui::test]
fn opening_settings_closes_the_folder_menu(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    press(vcx, "o secondary-,");
    assert!(is_open(vcx));
    assert!(view.read_with(vcx, |this, _| this.folder_menu().is_none()));
    press(vcx, "right escape");
    assert!(!is_open(vcx));
    assert_eq!(choice(&view, vcx), ThemeChoice::Light);
}

#[gpui::test]
fn settings_open_from_the_tag_box_and_give_focus_back_to_the_window(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    press(vcx, "t secondary-,");
    assert!(is_open(vcx));
    press(vcx, "right");
    assert_eq!(choice(&view, vcx), ThemeChoice::Light);
    press(vcx, "escape");
    press(vcx, "p");
    let kept = view.read_with(vcx, |this, cx| {
        this.list().read(cx).session().counters().kept
    });
    assert_eq!(kept, 1);
}

#[gpui::test]
fn settings_do_not_open_over_process_or_help(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (_, vcx) = open_window(cx, &fx);
    settle(vcx);
    for opener in ["secondary-e", "?"] {
        press(vcx, opener);
        press(vcx, "secondary-,");
        assert!(!is_open(vcx), "{opener}");
        press(vcx, "escape");
    }
    press(vcx, "secondary-,");
    assert!(is_open(vcx));
}

#[gpui::test]
fn a_failed_save_is_shown_on_the_screen(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (_, vcx) = open_window(cx, &fx);
    settle(vcx);
    db::open(&fx.db)
        .expect("open")
        .execute_batch("ALTER TABLE settings RENAME TO hidden")
        .expect("break saving");
    press(vcx, "secondary-,");
    assert!(vcx.debug_bounds("settings-notice").is_none());
    press(vcx, "right");
    assert!(vcx.debug_bounds("settings-notice").is_some());
}

#[gpui::test]
fn clicking_the_empty_screen_keeps_the_arrows_working(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    let before = position(&view, vcx);
    press(vcx, "secondary-,");
    click(vcx, "settings-screen");
    press(vcx, "right");
    assert_eq!(choice(&view, vcx), ThemeChoice::Light);
    assert_eq!(position(&view, vcx), before);
    press(vcx, "escape");
    assert!(!is_open(vcx));
}
