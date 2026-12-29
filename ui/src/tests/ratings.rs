use std::fs;

use gpui::{Entity, TestAppContext, VisualTestContext};
use sortie_core::db::load;
use sortie_core::{CancelFlag, Decision, FileState, Filter, Label, Rating, Row, ScanOptions, scan};

use super::{Fixture, open_window, settle};
use crate::SortieWindow;
use crate::file_list::FileListView;

const FILES: [&str; 3] = ["a.jpg", "b.jpg", "c.jpg"];

fn list_of(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> Entity<FileListView> {
    view.read_with(vcx, |this, _| this.list().clone())
}

fn cursor(list: &Entity<FileListView>, vcx: &mut VisualTestContext) -> String {
    list.read_with(vcx, |list, _| {
        list.selected()
            .map(|row| row.entry.name_lossy().into_owned())
            .unwrap_or_default()
    })
}

fn row(list: &Entity<FileListView>, name: &str, vcx: &mut VisualTestContext) -> Row {
    list.read_with(vcx, |list, _| {
        list.session()
            .rows()
            .iter()
            .find(|row| row.entry.name_lossy() == name)
            .cloned()
            .expect("file is listed")
    })
}

fn marks(list: &Entity<FileListView>, name: &str, vcx: &mut VisualTestContext) -> (Decision, u8) {
    let row = row(list, name, vcx);
    (row.decision, row.rating.stars())
}

fn saved(fx: &Fixture, name: &str) -> FileState {
    let options = ScanOptions {
        include_subfolders: false,
    };
    let entries = scan(&fx.photos, options, &CancelFlag::new()).entries;
    let (mut loaded, error) = load::states_for(Some(&fx.db), &fx.photos, &entries);
    assert!(error.is_none(), "reading the DB failed");
    let index = entries
        .iter()
        .position(|entry| entry.name_lossy() == name)
        .expect("file is in the scan");
    loaded.states.swap_remove(index)
}

#[gpui::test]
fn a_rating_keeps_advances_and_is_undone_in_one_step(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    let list = list_of(&view, vcx);
    vcx.simulate_keystrokes("4");
    settle(vcx);
    assert_eq!(cursor(&list, vcx), "b.jpg");
    assert_eq!(saved(&fx, "a.jpg").decision, Decision::Keep);
    assert_eq!(saved(&fx, "a.jpg").rating, Rating::new(4).expect("valid"));
    vcx.simulate_keystrokes("secondary-z");
    settle(vcx);
    assert_eq!(cursor(&list, vcx), "a.jpg");
    assert_eq!(saved(&fx, "a.jpg"), FileState::default());
}

#[gpui::test]
fn a_rating_on_a_rejected_file_keeps_it_rejected_and_advances(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    let list = list_of(&view, vcx);
    vcx.simulate_keystrokes("x left 2");
    assert_eq!(marks(&list, "a.jpg", vcx), (Decision::Reject, 2));
    assert_eq!(cursor(&list, vcx), "b.jpg");
    vcx.simulate_keystrokes("secondary-z");
    assert_eq!(marks(&list, "a.jpg", vcx), (Decision::Reject, 0));
}

#[gpui::test]
fn clearing_a_rating_and_labelling_stay_put_and_can_be_undone(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    let list = list_of(&view, vcx);
    vcx.simulate_keystrokes("3 left 0 6");
    assert_eq!(cursor(&list, vcx), "a.jpg");
    assert_eq!(marks(&list, "a.jpg", vcx), (Decision::Keep, 0));
    assert_eq!(row(&list, "a.jpg", vcx).label, Label::Red);
    vcx.simulate_keystrokes("secondary-z");
    assert_eq!(row(&list, "a.jpg", vcx).label, Label::None);
    vcx.simulate_keystrokes("secondary-z");
    assert_eq!(marks(&list, "a.jpg", vcx), (Decision::Keep, 3));
    vcx.simulate_keystrokes("secondary-z");
    settle(vcx);
    assert_eq!(saved(&fx, "a.jpg"), FileState::default());
}

#[gpui::test]
fn rating_in_a_filtered_view_can_be_undone(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    let list = list_of(&view, vcx);
    let undecided = Filter::default().with_decision(Some(Decision::Undecided));
    view.update(vcx, |this, cx| this.set_filter(undecided, cx));
    vcx.simulate_keystrokes("5");
    assert_eq!(list.read_with(vcx, |list, _| list.visible_count()), 2);
    assert_eq!(cursor(&list, vcx), "b.jpg");
    vcx.simulate_keystrokes("secondary-z");
    assert_eq!(list.read_with(vcx, |list, _| list.visible_count()), 3);
    assert_eq!(cursor(&list, vcx), "a.jpg");
    assert_eq!(marks(&list, "a.jpg", vcx), (Decision::Undecided, 0));
}

#[gpui::test]
fn rating_a_selection_is_one_undo_step(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    let list = list_of(&view, vcx);
    vcx.simulate_keystrokes("x shift-right 4");
    assert_eq!(marks(&list, "b.jpg", vcx), (Decision::Keep, 4));
    assert_eq!(marks(&list, "c.jpg", vcx), (Decision::Keep, 4));
    vcx.simulate_keystrokes("secondary-z");
    settle(vcx);
    assert_eq!(saved(&fx, "b.jpg"), FileState::default());
    assert_eq!(saved(&fx, "c.jpg"), FileState::default());
    assert_eq!(saved(&fx, "a.jpg").decision, Decision::Reject);
}

#[gpui::test]
fn undo_in_the_tag_box_waits_until_it_is_empty(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    let list = list_of(&view, vcx);
    vcx.simulate_keystrokes("t");
    vcx.simulate_input("beach");
    vcx.simulate_keystrokes("enter");
    assert!(row(&list, "a.jpg", vcx).tags.contains("beach"));
    vcx.simulate_input("sea");
    vcx.simulate_keystrokes("secondary-z");
    assert!(row(&list, "a.jpg", vcx).tags.contains("beach"));
    vcx.simulate_keystrokes("backspace backspace backspace secondary-z");
    settle(vcx);
    assert!(row(&list, "a.jpg", vcx).tags.is_empty());
    assert!(saved(&fx, "a.jpg").tags.is_empty());
}

#[gpui::test]
fn undo_in_the_process_panel_leaves_marks_alone(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    let list = list_of(&view, vcx);
    vcx.simulate_keystrokes("4 secondary-e");
    settle(vcx);
    assert!(view.read_with(vcx, |this, _| this.process.is_some()));
    vcx.simulate_keystrokes("secondary-z");
    settle(vcx);
    assert_eq!(marks(&list, "a.jpg", vcx), (Decision::Keep, 4));
    vcx.simulate_keystrokes("escape");
    assert!(view.read_with(vcx, |this, _| this.process.is_none()));
    vcx.simulate_keystrokes("secondary-z");
    assert_eq!(marks(&list, "a.jpg", vcx), (Decision::Undecided, 0));
}

#[gpui::test]
fn undo_history_survives_a_rescan_of_the_folder(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    let list = list_of(&view, vcx);
    vcx.simulate_keystrokes("4");
    settle(vcx);
    view.update(vcx, |this, cx| this.toggle_subfolders(cx));
    settle(vcx);
    assert_eq!(marks(&list, "a.jpg", vcx), (Decision::Keep, 4));
    vcx.simulate_keystrokes("secondary-z");
    settle(vcx);
    assert_eq!(saved(&fx, "a.jpg"), FileState::default());
}

#[gpui::test]
fn undo_history_is_cleared_by_opening_another_folder(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let other = fx.out.clone();
    fs::create_dir_all(&other).expect("other folder");
    fs::write(other.join("d.jpg"), b"not really a jpeg").expect("write photo");
    let (view, vcx) = open_window(cx, &fx);
    let list = list_of(&view, vcx);
    vcx.simulate_keystrokes("4");
    settle(vcx);
    view.update(vcx, |this, cx| this.open_path(other, cx));
    settle(vcx);
    view.update(vcx, |this, cx| this.open_path(fx.photos.clone(), cx));
    settle(vcx);
    vcx.simulate_keystrokes("secondary-z");
    settle(vcx);
    assert_eq!(marks(&list, "a.jpg", vcx), (Decision::Keep, 4));
}
