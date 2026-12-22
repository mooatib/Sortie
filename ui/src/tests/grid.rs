use gpui::TestAppContext;

use super::{Fixture, open_window, settle};

#[gpui::test]
fn column_change_keeps_selected_tile_in_view(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..60).map(|i| format!("p{i:02}.jpg")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let fx = Fixture::new(&refs);
    let (view, vcx) = open_window(cx, &fx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    vcx.simulate_keystrokes("g");
    list.update(vcx, |list, cx| list.record_grid_width(1200.0, cx));
    settle(vcx);
    for _ in 0..40 {
        vcx.simulate_keystrokes("down");
    }
    settle(vcx);
    let (top, columns, selected) = list.update(vcx, |list, cx| {
        list.record_grid_width(300.0, cx);
        (
            list.grid_scroll.logical_scroll_top_index(),
            list.columns,
            list.selected()
                .map(|row| row.entry.name_lossy().into_owned()),
        )
    });
    let selected = selected.expect("a tile is selected");
    let position = names
        .iter()
        .position(|name| *name == selected)
        .expect("selected tile is in the fixture");
    let row = position / columns;
    assert!(
        top == row,
        "scroll must be anchored to row {row} but is at {top}"
    );
}
