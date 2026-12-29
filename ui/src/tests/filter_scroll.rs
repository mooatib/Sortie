use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};

use super::{Fixture, open_window, settle};
use crate::file_list::{FileListView, ViewMode};

const SELECTED: &str = "55.jpg";

fn click(vcx: &mut VisualTestContext, selector: &'static str) {
    let bounds = vcx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is laid out"));
    vcx.simulate_click(bounds.center(), Modifiers::none());
    settle(vcx);
}

fn assert_selected_on_screen(
    list: &Entity<FileListView>,
    vcx: &mut VisualTestContext,
    mode: ViewMode,
    step: &str,
) {
    let (current, name, handle) = list.read_with(vcx, |list, _| {
        let handle = match list.view_mode() {
            ViewMode::Grid => &list.grid_scroll,
            ViewMode::Photo | ViewMode::List => &list.scroll,
        };
        let name = list
            .selected()
            .map(|row| row.entry.name_lossy().into_owned());
        (
            list.view_mode(),
            name,
            handle.0.borrow().base_handle.clone(),
        )
    });
    assert_eq!(current, mode, "{step}");
    assert_eq!(name.as_deref(), Some(SELECTED), "{step}");
    assert!(
        handle.offset().y < px(0.),
        "{step}: {mode:?} is at the top, so it was not scrolled"
    );
    let selector = match mode {
        ViewMode::Grid => "tile-55.jpg",
        ViewMode::Photo | ViewMode::List => "row-55.jpg",
    };
    let item = vcx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{step}: {selector} is not rendered"));
    let viewport = handle.bounds();
    assert!(
        item.top() >= viewport.top() && item.bottom() <= viewport.bottom(),
        "{step}: {selector} at {item:?} is outside {viewport:?}"
    );
}

fn filtering_keeps_the_selected_file_on_screen(
    cx: &mut TestAppContext,
    first: (ViewMode, &'static str),
    second: (ViewMode, &'static str),
) {
    let names: Vec<String> = (0..60).map(|ix| format!("{ix:02}.jpg")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let fx = Fixture::new(&names);
    let (view, vcx) = open_window(cx, &fx);
    vcx.simulate_resize(size(px(1200.), px(780.)));
    settle(vcx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    let visible = |vcx: &mut VisualTestContext| list.read_with(vcx, |list, _| list.visible_count());
    vcx.simulate_keystrokes("x x x x");
    vcx.simulate_keystrokes(&["right"; 51].join(" "));
    settle(vcx);
    click(vcx, first.1);
    assert_selected_on_screen(&list, vcx, first.0, "before filtering");

    for (filter, count) in [("count-undecided", 56), ("count-all", 60)] {
        click(vcx, filter);
        assert_eq!(visible(vcx), count);
        assert_selected_on_screen(&list, vcx, first.0, filter);
        click(vcx, second.1);
        assert_selected_on_screen(&list, vcx, second.0, filter);
        click(vcx, first.1);
        assert_selected_on_screen(&list, vcx, first.0, filter);
    }
}

#[gpui::test]
fn filtering_in_grid_keeps_the_selected_file_on_screen(cx: &mut TestAppContext) {
    filtering_keeps_the_selected_file_on_screen(
        cx,
        (ViewMode::Grid, "view-grid"),
        (ViewMode::List, "view-list"),
    );
}

#[gpui::test]
fn filtering_in_list_keeps_the_selected_file_on_screen(cx: &mut TestAppContext) {
    filtering_keeps_the_selected_file_on_screen(
        cx,
        (ViewMode::List, "view-list"),
        (ViewMode::Grid, "view-grid"),
    );
}
