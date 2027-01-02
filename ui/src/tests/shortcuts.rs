use std::collections::HashSet;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use sortie_core::db;
use sortie_core::db::settings::{load_settings, save_settings};
use sortie_core::{Key, Setting, Shortcut, ShortcutChange, Shortcuts, ThemeChoice};

use super::settings_screen::{click, is_open, press, release};
use super::{Fixture, open_window, settle};
use crate::SortieWindow;
use crate::i18n::Language;
use crate::shortcut_help::{all_rows, close_hint, shortcut_sections};
use crate::shortcut_settings::Edit;
use crate::shortcuts::{key_label, key_text, shortcut_name};

fn ready<'a>(
    cx: &'a mut TestAppContext,
    fx: &Fixture,
) -> (Entity<SortieWindow>, &'a mut VisualTestContext) {
    let (view, vcx) = open_window(cx, fx);
    settle(vcx);
    (view, vcx)
}

fn change(shortcut: Shortcut, text: &str) -> ShortcutChange {
    ShortcutChange {
        shortcut,
        key: (text != "none").then(|| Key::parse(text).expect("key")),
    }
}

fn give(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext, shortcut: Shortcut, text: &str) {
    view.update(vcx, |this, cx| {
        this.change_shortcut(change(shortcut, text), cx);
    });
    settle(vcx);
}

fn held(
    view: &Entity<SortieWindow>,
    vcx: &mut VisualTestContext,
    shortcut: Shortcut,
) -> Option<String> {
    view.read_with(vcx, |this, _| {
        this.shortcuts().key(shortcut).map(Key::to_string)
    })
}

fn stored(fx: &Fixture, name: &str) -> Option<String> {
    db::open(&fx.db)
        .expect("open")
        .query_row("SELECT value FROM settings WHERE key = ?1", [name], |row| {
            row.get(0)
        })
        .ok()
}

fn stored_rows(fx: &Fixture) -> i64 {
    db::open(&fx.db)
        .expect("open")
        .query_row(
            "SELECT count(*) FROM settings WHERE key LIKE 'shortcut.%'",
            [],
            |row| row.get(0),
        )
        .expect("count")
}

fn store(fx: &Fixture, rows: &[(&str, &str)]) {
    let conn = db::open(&fx.db).expect("open");
    for (key, value) in rows {
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)",
            [key, value],
        )
        .expect("row");
    }
}

fn kept(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> usize {
    view.read_with(vcx, |this, cx| {
        this.list().read(cx).session().counters().kept
    })
}

fn open_row(vcx: &mut VisualTestContext, shortcut: Shortcut) {
    let steps = 2 + shortcut_sections()
        .flat_map(|(_, shortcuts)| shortcuts)
        .position(|listed| listed == shortcut)
        .expect("listed");
    click(vcx, "open-settings");
    for _ in 0..steps {
        vcx.simulate_keystrokes("down");
    }
    settle(vcx);
}

fn recording(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> bool {
    view.read_with(vcx, |this, _| this.settings_screen.is_recording())
}

fn idle(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> bool {
    view.read_with(vcx, |this, _| this.settings_screen.edit == Edit::Idle)
}

fn shown(vcx: &mut VisualTestContext, selector: &'static str) -> bool {
    vcx.debug_bounds(selector).is_some()
}

fn help_keys(vcx: &mut VisualTestContext, description: &str) -> String {
    vcx.update(|_, cx| {
        all_rows(cx)
            .into_iter()
            .find(|(_, text)| text == description)
            .map(|(keys, _)| keys)
            .unwrap_or_else(|| panic!("{description} is in the help"))
    })
}

fn label(text: &str) -> String {
    key_label(&Key::parse(text).expect("key"), Language::En)
}

#[gpui::test]
fn a_new_key_works_at_once_and_after_a_restart(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    open_row(vcx, Shortcut::MarkKeep);
    press(vcx, "enter");
    assert!(recording(&view, vcx));
    press(vcx, "k");
    assert!(idle(&view, vcx));
    assert_eq!(stored(&fx, "shortcut.keep").as_deref(), Some("k"));
    assert_eq!(stored_rows(&fx), 1);

    press(vcx, "escape p");
    assert_eq!(kept(&view, vcx), 0, "the old key stopped working");
    press(vcx, "k");
    assert_eq!(kept(&view, vcx), 1);

    let (view, vcx) = ready(cx, &fx);
    let before = kept(&view, vcx);
    press(vcx, "down p");
    assert_eq!(kept(&view, vcx), before);
    press(vcx, "u k");
    assert_eq!(held(&view, vcx, Shortcut::MarkKeep).as_deref(), Some("k"));
    assert!(kept(&view, vcx) > 0);
}

#[gpui::test]
fn a_used_key_changes_nothing_until_replace_is_chosen(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    open_row(vcx, Shortcut::MarkKeep);
    for cancel in ["enter", "escape", "left right enter"] {
        press(vcx, "enter x");
        assert!(shown(vcx, "shortcut-conflict"));
        press(vcx, "down backspace");
        assert!(shown(vcx, "shortcut-conflict"), "the question stays");
        press(vcx, cancel);
        assert!(!shown(vcx, "shortcut-conflict"), "{cancel}");
        assert!(is_open(vcx), "{cancel}");
        assert_eq!(held(&view, vcx, Shortcut::MarkKeep).as_deref(), Some("p"));
        assert_eq!(stored_rows(&fx), 0);
    }
    press(vcx, "enter x left enter");
    assert_eq!(held(&view, vcx, Shortcut::MarkKeep).as_deref(), Some("x"));
    assert_eq!(held(&view, vcx, Shortcut::MarkReject), None);
    assert_eq!(stored(&fx, "shortcut.keep").as_deref(), Some("x"));
    assert_eq!(stored(&fx, "shortcut.reject").as_deref(), Some("none"));
    press(vcx, "escape x");
    assert_eq!(kept(&view, vcx), 1);
}

#[gpui::test]
fn the_mouse_can_change_replace_cancel_and_reset(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    for language in [Language::En, Language::Fr] {
        vcx.update(|window, cx| {
            cx.set_global(language);
            window.refresh();
        });
        open_row(vcx, Shortcut::MarkUndecided);
        click(vcx, "key-shortcut.keep");
        press(vcx, "x");
        click(vcx, "shortcut-cancel");
        assert_eq!(held(&view, vcx, Shortcut::MarkKeep).as_deref(), Some("p"));
        click(vcx, "key-shortcut.keep");
        press(vcx, "x");
        click(vcx, "shortcut-replace");
        assert_eq!(held(&view, vcx, Shortcut::MarkKeep).as_deref(), Some("x"));
        click(vcx, "reset-shortcut.keep");
        click(vcx, "reset-shortcut.reject");
        assert_eq!(held(&view, vcx, Shortcut::MarkReject).as_deref(), Some("x"));
        assert_eq!(stored_rows(&fx), 0);
        click(vcx, "settings-close");
    }
}

#[gpui::test]
fn a_fixed_key_can_only_be_cancelled(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    open_row(vcx, Shortcut::OpenFolder);
    press(vcx, "enter secondary-v");
    assert!(shown(vcx, "shortcut-conflict"));
    assert!(!shown(vcx, "shortcut-replace"));
    press(vcx, "left enter");
    assert!(!shown(vcx, "shortcut-conflict"));
    assert_eq!(
        held(&view, vcx, Shortcut::OpenFolder).as_deref(),
        Some("secondary-o")
    );
}

#[gpui::test]
fn one_shortcut_or_all_can_be_reset(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    give(&view, vcx, Shortcut::MarkKeep, "k");
    give(&view, vcx, Shortcut::ZoomIn, "p");
    give(&view, vcx, Shortcut::ToggleGrid, "j");
    open_row(vcx, Shortcut::MarkKeep);

    press(vcx, "delete");
    assert!(shown(vcx, "shortcut-conflict"), "p is used by Zoom in");
    press(vcx, "enter");
    assert_eq!(held(&view, vcx, Shortcut::MarkKeep).as_deref(), Some("k"));
    press(vcx, "backspace left enter");
    assert_eq!(held(&view, vcx, Shortcut::MarkKeep).as_deref(), Some("p"));
    assert_eq!(held(&view, vcx, Shortcut::ZoomIn), None);
    assert_eq!(stored(&fx, "shortcut.keep"), None);

    for _ in 0..=Shortcut::ALL.len() {
        vcx.simulate_keystrokes("down");
    }
    press(vcx, "enter");
    view.read_with(vcx, |this, _| {
        assert_eq!(this.shortcuts(), &Shortcuts::default());
    });
    assert_eq!(stored_rows(&fx), 0);
    press(vcx, "escape g");
    assert!(shown(vcx, "view-grid"));
}

#[gpui::test]
fn a_shortcut_without_a_key_disappears_from_hints_and_can_get_one_again(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    give(&view, vcx, Shortcut::ToggleGrid, "none");
    assert_eq!(stored(&fx, "shortcut.toggle-grid").as_deref(), Some("none"));
    assert_eq!(vcx.update(|_, cx| key_text(Shortcut::ToggleGrid, cx)), None);
    let grid = shortcut_name(Shortcut::ToggleGrid, Language::En);
    assert_eq!(help_keys(vcx, &grid), "None");

    open_row(vcx, Shortcut::ToggleGrid);
    press(vcx, "enter j escape");
    assert_eq!(help_keys(vcx, &grid), "J");
    assert_eq!(stored(&fx, "shortcut.toggle-grid").as_deref(), Some("j"));
}

#[gpui::test]
fn help_shows_the_current_keys_without_dangling_separators(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    let labels = "Set the label to red, yellow, green or blue";
    assert_eq!(help_keys(vcx, labels), "6 / 7 / 8 / 9");
    assert_eq!(help_keys(vcx, "Open a folder"), label("secondary-o"));
    give(&view, vcx, Shortcut::SetLabelRed, "f6");
    assert_eq!(help_keys(vcx, labels), "F6 / 7 / 8 / 9");
    give(&view, vcx, Shortcut::SetLabelRed, "none");
    assert_eq!(help_keys(vcx, "Set the label to red"), "None");
    assert_eq!(help_keys(vcx, "Set the label to yellow"), "7");

    assert_eq!(vcx.update(|_, cx| close_hint(cx)), "? or Escape");
    give(&view, vcx, Shortcut::ToggleShortcutHelp, "none");
    assert_eq!(vcx.update(|_, cx| close_hint(cx)), "Escape");
    vcx.update(|_, cx| cx.set_global(Language::Fr));
    assert_eq!(vcx.update(|_, cx| close_hint(cx)), "Échap");
}

#[gpui::test]
fn open_and_close_pairs_follow_their_key(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    give(&view, vcx, Shortcut::ToggleShortcutHelp, "f1");
    give(&view, vcx, Shortcut::ToggleFolderMenu, "j");
    press(vcx, "? o");
    view.read_with(vcx, |this, _| {
        assert!(!this.shortcut_help);
        assert!(this.folder_menu().is_none());
    });
    press(vcx, "f1");
    assert!(view.read_with(vcx, |this, _| this.shortcut_help));
    press(vcx, "f1 j");
    view.read_with(vcx, |this, _| {
        assert!(!this.shortcut_help);
        assert!(this.folder_menu().is_some());
    });
    press(vcx, "j");
    assert!(view.read_with(vcx, |this, _| this.folder_menu().is_none()));
}

#[gpui::test]
fn the_same_key_is_allowed_in_separate_places(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    open_row(vcx, Shortcut::RunProcess);
    press(vcx, "enter x");
    assert!(idle(&view, vcx));
    assert_eq!(held(&view, vcx, Shortcut::RunProcess).as_deref(), Some("x"));
    assert_eq!(held(&view, vcx, Shortcut::MarkReject).as_deref(), Some("x"));
}

#[gpui::test]
fn invalid_saved_shortcuts_fall_back_and_other_settings_load(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    ready(cx, &fx);
    store(
        &fx,
        &[
            ("shortcut.keep", "banana"),
            ("shortcut.open-folder", "secondary-v"),
            ("shortcut.unknown", "k"),
            ("shortcut.toggle-grid", "j"),
            ("theme", "dark"),
        ],
    );
    let (view, vcx) = ready(cx, &fx);
    view.read_with(vcx, |this, _| {
        assert_eq!(this.theme_choice(), ThemeChoice::Dark);
        assert_eq!(this.storage_notice(), None);
    });
    assert_eq!(held(&view, vcx, Shortcut::ToggleGrid).as_deref(), Some("j"));
    press(vcx, "p");
    assert_eq!(kept(&view, vcx), 1);
}

#[gpui::test]
fn recording_runs_no_action_and_escape_cancels(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    open_row(vcx, Shortcut::MarkKeep);
    press(vcx, "enter");
    vcx.simulate_modifiers_change(Modifiers::control());
    vcx.simulate_modifiers_change(Modifiers::none());
    settle(vcx);
    assert!(recording(&view, vcx), "a modifier alone is not a key");
    press(vcx, "escape");
    assert!(idle(&view, vcx));
    assert!(is_open(vcx));

    press(vcx, "enter secondary-o");
    assert!(!vcx.did_prompt_for_paths());
    assert!(shown(vcx, "shortcut-conflict"));
    press(vcx, "escape enter down");
    assert!(!recording(&view, vcx));
    assert!(shown(vcx, "shortcut-conflict"), "down is recorded");
    press(vcx, "escape");
    assert_eq!(stored_rows(&fx), 0);
}

#[gpui::test]
fn a_click_elsewhere_or_closing_ends_the_recording(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    open_row(vcx, Shortcut::MarkUndecided);
    press(vcx, "enter");
    click(vcx, "row-shortcut.reject");
    assert!(idle(&view, vcx));
    press(vcx, "enter");
    click(vcx, "key-shortcut.keep");
    view.read_with(vcx, |this, _| {
        assert_eq!(
            this.settings_screen.edit,
            Edit::Recording(Shortcut::MarkKeep)
        );
    });
    click(vcx, "settings-close");
    press(vcx, "p");
    assert_eq!(kept(&view, vcx), 1);
    assert_eq!(stored_rows(&fx), 0);
}

#[gpui::test]
fn a_key_that_types_text_never_acts_in_the_tag_box(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    give(&view, vcx, Shortcut::UndoEdit, "k");
    give(&view, vcx, Shortcut::OpenFolder, "j");
    press(vcx, "p");
    assert_eq!(kept(&view, vcx), 1);
    press(vcx, "t k j");
    assert_eq!(kept(&view, vcx), 1, "undo did not run");
    assert!(!vcx.did_prompt_for_paths());
    view.read_with(vcx, |this, cx| {
        assert_eq!(this.tag_input().read(cx).text(), "kj");
    });
    press(vcx, "escape k");
    assert_eq!(kept(&view, vcx), 0);
    press(vcx, "j");
    assert!(vcx.did_prompt_for_paths());
}

#[gpui::test]
fn option_and_altgr_combinations_count_as_typing(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    let typing = if cfg!(target_os = "macos") {
        "alt-k"
    } else {
        "secondary-alt-k"
    };
    give(&view, vcx, Shortcut::UndoEdit, typing);
    press(vcx, "p t");
    press(vcx, typing);
    assert_eq!(kept(&view, vcx), 1);
    press(vcx, "escape");
    press(vcx, typing);
    assert_eq!(kept(&view, vcx), 0);
}

#[gpui::test]
fn settings_open_from_the_top_bar_without_any_shortcut(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    for shortcut in Shortcut::ALL {
        view.update(vcx, |this, cx| {
            this.change_shortcut(change(*shortcut, "none"), cx);
        });
    }
    settle(vcx);
    press(vcx, "secondary-,");
    assert!(!is_open(vcx));
    click(vcx, "open-settings");
    assert!(is_open(vcx));
    press(vcx, "down down enter i");
    assert_eq!(held(&view, vcx, Shortcut::SelectUp).as_deref(), Some("i"));
}

#[gpui::test]
fn all_shortcuts_can_be_viewed_from_settings_without_their_key(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    give(&view, vcx, Shortcut::ToggleShortcutHelp, "none");
    for language in [Language::En, Language::Fr] {
        vcx.update(|window, cx| {
            cx.set_global(language);
            window.refresh();
        });
        click(vcx, "open-settings");
        click(vcx, "shortcuts-show-all");
        assert!(view.read_with(vcx, |this, _| this.shortcut_help));
        assert!(!is_open(vcx), "help replaces Settings");
        press(vcx, "escape");

        click(vcx, "open-settings");
        press(vcx, "down enter");
        assert!(view.read_with(vcx, |this, _| this.shortcut_help));
        press(vcx, "escape");
        assert!(!view.read_with(vcx, |this, _| this.shortcut_help));
    }
    let before = kept(&view, vcx);
    press(vcx, "p");
    assert_eq!(kept(&view, vcx), before + 1, "focus is back on the window");
}

#[gpui::test]
fn every_row_scrolls_into_view_when_focused(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (_, vcx) = ready(cx, &fx);
    vcx.simulate_resize(gpui::size(gpui::px(700.), gpui::px(400.)));
    for language in [Language::En, Language::Fr] {
        vcx.update(|window, cx| {
            cx.set_global(language);
            window.refresh();
        });
        click(vcx, "open-settings");
        let listed: Vec<Shortcut> = shortcut_sections()
            .flat_map(|(_, shortcuts)| shortcuts)
            .collect();
        assert_eq!(
            listed.iter().collect::<HashSet<_>>().len(),
            Shortcut::ALL.len()
        );
        press(vcx, "down");
        for shortcut in listed {
            press(vcx, "down enter escape");
            let selector: &'static str =
                Box::leak(format!("row-{}", shortcut.stored_name()).into_boxed_str());
            let row = vcx.debug_bounds(selector).expect("row");
            let screen = vcx.debug_bounds("settings-rows").expect("rows");
            assert!(
                row.top() >= screen.top() && row.bottom() <= screen.bottom(),
                "{shortcut:?} {row:?} {screen:?}"
            );
            press(vcx, "enter escape enter secondary-o");
            if let Some(answer) = vcx.debug_bounds("shortcut-cancel") {
                assert!(answer.bottom() <= screen.bottom(), "{shortcut:?}");
                press(vcx, "escape");
            }
            press(vcx, "backspace");
        }
        press(vcx, "escape");
    }
}

#[gpui::test]
fn a_shortcut_changed_before_loading_wins_and_is_saved(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    ready(cx, &fx);
    store(
        &fx,
        &[("shortcut.reject", "k"), ("shortcut.toggle-grid", "j")],
    );
    let db = fx.db.clone();
    let (view, vcx) = cx.add_window_view(|window, cx| {
        let mut view = SortieWindow::new(window, cx, Some(db), None);
        view.change_shortcut(change(Shortcut::MarkKeep, "k"), cx);
        view.change_shortcut(change(Shortcut::ToggleGrid, "g"), cx);
        view
    });
    settle(vcx);
    assert_eq!(held(&view, vcx, Shortcut::MarkKeep).as_deref(), Some("k"));
    assert_eq!(held(&view, vcx, Shortcut::MarkReject), None);
    assert_eq!(stored(&fx, "shortcut.toggle-grid"), None);
    let conn = db::open(&fx.db).expect("open");
    let reloaded = load_settings(&conn).expect("load").shortcuts;
    view.read_with(vcx, |this, _| assert_eq!(this.shortcuts(), &reloaded));
}

#[gpui::test]
fn preloaded_shortcuts_are_bound_before_the_settings_are_loaded(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    ready(cx, &fx);
    let mut conn = db::open(&fx.db).expect("open");
    let saved = Setting::Shortcut(change(Shortcut::ToggleGrid, "j"));
    save_settings(&mut conn, &[saved]).expect("save");
    let settings = load_settings(&conn).expect("load");
    let (_, vcx) = cx.add_window_view(|window, cx| {
        let mut view = SortieWindow::new(window, cx, None, None);
        view.use_preloaded_settings(settings, cx);
        view
    });
    let shown = vcx.update(|_, cx| key_text(Shortcut::ToggleGrid, cx));
    assert_eq!(shown.as_deref(), Some("J"));
}

fn hold(vcx: &mut VisualTestContext, key: &str) {
    for _ in 0..3 {
        vcx.simulate_keystrokes(key);
        settle(vcx);
    }
}

#[gpui::test]
fn holding_enter_to_start_does_not_record_it(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    open_row(vcx, Shortcut::RunProcess);
    hold(vcx, "enter");
    assert!(recording(&view, vcx));
    release(vcx, "enter");
    assert!(recording(&view, vcx));
    assert_eq!(stored_rows(&fx), 0);

    hold(vcx, "enter");
    assert!(idle(&view, vcx), "Enter is recorded once after its release");
    assert_eq!(
        held(&view, vcx, Shortcut::RunProcess).as_deref(),
        Some("enter")
    );
}

#[gpui::test]
fn holding_a_recorded_enter_leaves_the_question_open(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    open_row(vcx, Shortcut::MarkKeep);
    press(vcx, "enter");
    hold(vcx, "enter");
    assert!(shown(vcx, "shortcut-conflict"));
    release(vcx, "enter");
    press(vcx, "left enter");
    assert_eq!(
        held(&view, vcx, Shortcut::MarkKeep).as_deref(),
        Some("enter")
    );
    assert_eq!(held(&view, vcx, Shortcut::OpenPhoto), None);
}

#[gpui::test]
fn enter_works_again_after_the_window_was_left_while_holding_it(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    vcx.update(|window, _| window.activate_window());
    settle(vcx);
    open_row(vcx, Shortcut::RunProcess);
    hold(vcx, "enter");
    vcx.deactivate_window();
    vcx.update(|window, _| window.activate_window());
    settle(vcx);
    press(vcx, "enter");
    assert_eq!(
        held(&view, vcx, Shortcut::RunProcess).as_deref(),
        Some("enter")
    );
}

fn break_saving(fx: &Fixture) {
    db::open(&fx.db)
        .expect("open")
        .execute_batch("ALTER TABLE settings RENAME TO hidden")
        .expect("break saving");
}

fn repair_saving(fx: &Fixture) {
    db::open(&fx.db)
        .expect("open")
        .execute_batch("ALTER TABLE hidden RENAME TO settings")
        .expect("repair saving");
}

#[gpui::test]
fn a_replaced_key_is_saved_after_a_failed_save(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    give(&view, vcx, Shortcut::MarkKeep, "k");
    break_saving(&fx);
    give(&view, vcx, Shortcut::MarkReject, "k");
    repair_saving(&fx);
    give(&view, vcx, Shortcut::MarkReject, "k");
    assert_eq!(stored(&fx, "shortcut.keep").as_deref(), Some("none"));
    assert_eq!(stored(&fx, "shortcut.reject").as_deref(), Some("k"));
}

#[gpui::test]
fn resetting_unchanged_shortcuts_does_nothing(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    break_saving(&fx);
    click(vcx, "open-settings");
    press(vcx, &vec!["down"; Shortcut::ALL.len() + 2].join(" "));
    press(vcx, "enter");
    assert!(view.read_with(vcx, |this, _| this.storage_notice().is_none()));
}

#[gpui::test]
fn quitting_right_after_a_reset_keeps_it(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = ready(cx, &fx);
    view.update(vcx, |this, cx| {
        this.change_shortcut(change(Shortcut::MarkKeep, "k"), cx);
        this.change_shortcut(change(Shortcut::MarkKeep, "p"), cx);
    });
    vcx.cx.quit();
    assert_eq!(stored_rows(&fx), 0);
}
