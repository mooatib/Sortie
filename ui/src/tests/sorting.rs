use gpui::{Entity, TestAppContext, VisualTestContext};

use super::{Fixture, open_window, settle};
use crate::actions::{SortByName, SortByType};
use crate::file_list::FileListView;

fn row_names(list: &Entity<FileListView>, vcx: &mut VisualTestContext) -> Vec<String> {
    list.read_with(vcx, |list, _| {
        list.session()
            .rows()
            .iter()
            .map(|row| row.entry.name_lossy().into_owned())
            .collect()
    })
}

fn selected_name(list: &Entity<FileListView>, vcx: &mut VisualTestContext) -> String {
    list.read_with(vcx, |list, _| {
        list.selected()
            .map(|row| row.entry.name_lossy().into_owned())
            .unwrap_or_default()
    })
}

#[gpui::test]
fn sorting_by_name_twice_reverses_the_rows_and_keeps_the_selection(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg", "c.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    vcx.simulate_keystrokes("down");
    let selected = selected_name(&list, vcx);
    vcx.dispatch_action(SortByName);
    settle(vcx);
    assert_eq!(row_names(&list, vcx), vec!["c.jpg", "b.jpg", "a.jpg"]);
    assert_eq!(selected_name(&list, vcx), selected);
}

#[gpui::test]
fn sort_by_type_orders_by_extension(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.png", "b.JPG", "c.png"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    vcx.dispatch_action(SortByType);
    settle(vcx);
    assert_eq!(row_names(&list, vcx), vec!["b.JPG", "a.png", "c.png"]);
}

#[gpui::test]
fn latest_sort_wins_when_several_are_requested(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg", "c.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    vcx.dispatch_action(SortByName);
    vcx.dispatch_action(SortByName);
    settle(vcx);
    assert_eq!(row_names(&list, vcx), vec!["a.jpg", "b.jpg", "c.jpg"]);
}
