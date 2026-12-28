use gpui::{TestAppContext, VisualTestContext};
use sortie_core::db::load;
use sortie_core::{CancelFlag, Common, Decision, Filter, ScanOptions, scan};

use super::{Fixture, open_window, settle};

fn selected_name(
    list: &gpui::Entity<crate::file_list::FileListView>,
    vcx: &mut VisualTestContext,
) -> String {
    list.read_with(vcx, |list, _| {
        list.selected()
            .map(|row| row.entry.name_lossy().into_owned())
            .unwrap_or_default()
    })
}

fn scanned(fx: &Fixture) -> Vec<sortie_core::FileEntry> {
    scan(
        &fx.photos,
        ScanOptions {
            include_subfolders: false,
        },
        &CancelFlag::new(),
    )
    .entries
}

fn saved_decision(fx: &Fixture, name: &str) -> Decision {
    let entries = scanned(fx);
    let (loaded, error) = load::states_for(Some(&fx.db), &fx.photos, &entries);
    assert!(error.is_none(), "reading the DB failed");
    let index = entries
        .iter()
        .position(|entry| entry.name_lossy() == name)
        .expect("file is in the scan");
    loaded.states[index].decision
}

fn saved_tags(fx: &Fixture) -> Vec<String> {
    let entries = scanned(fx);
    let (loaded, _) = load::states_for(Some(&fx.db), &fx.photos, &entries);
    loaded.known_tags
}

#[gpui::test]
fn keep_mark_is_saved_to_db(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    vcx.simulate_keystrokes("down");
    let name = selected_name(&list, vcx);
    vcx.simulate_keystrokes("p");
    settle(vcx);
    assert_eq!(saved_decision(&fx, &name), Decision::Keep);
}

#[gpui::test]
fn tag_typed_in_input_is_saved(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    vcx.simulate_keystrokes("down");
    let name = selected_name(&list, vcx);
    vcx.simulate_keystrokes("t");
    vcx.simulate_input("holiday");
    vcx.simulate_keystrokes("enter");
    vcx.simulate_keystrokes("escape");
    settle(vcx);
    let in_session = list.read_with(vcx, |list, _| {
        list.selected()
            .is_some_and(|row| row.tags.contains("holiday"))
    });
    assert!(in_session, "the tag should be on the selected file");
    assert!(
        saved_tags(&fx).iter().any(|tag| tag == "holiday"),
        "the tag should be in the DB"
    );
    vcx.simulate_keystrokes("p");
    settle(vcx);
    assert_eq!(
        saved_decision(&fx, &name),
        Decision::Keep,
        "escape should return focus to the window"
    );
}

#[gpui::test]
fn undo_returns_to_the_file_and_saves_its_old_state(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg", "c.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    vcx.simulate_keystrokes("x");
    settle(vcx);
    assert_eq!(saved_decision(&fx, "a.jpg"), Decision::Reject);
    assert_eq!(selected_name(&list, vcx), "b.jpg");
    vcx.simulate_keystrokes("secondary-z");
    settle(vcx);
    assert_eq!(selected_name(&list, vcx), "a.jpg");
    assert_eq!(saved_decision(&fx, "a.jpg"), Decision::Undecided);
}

#[gpui::test]
fn undo_brings_back_a_file_hidden_by_the_filter(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg", "c.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    let undecided = Filter::default().with_decision(Some(Decision::Undecided));
    view.update(vcx, |this, cx| this.set_filter(undecided, cx));
    vcx.simulate_keystrokes("p");
    assert_eq!(list.read_with(vcx, |list, _| list.visible_count()), 2);
    vcx.simulate_keystrokes("secondary-z");
    assert_eq!(list.read_with(vcx, |list, _| list.visible_count()), 3);
    assert_eq!(selected_name(&list, vcx), "a.jpg");
}

#[gpui::test]
fn undo_reselects_every_file_of_a_bulk_edit(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg", "c.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    vcx.simulate_keystrokes("shift-right 5 right secondary-z");
    let summary = list.read_with(vcx, |list, _| list.selection_summary());
    assert_eq!(summary.count, 2);
    assert_eq!(summary.decision, Common::Same(Decision::Undecided));
}
