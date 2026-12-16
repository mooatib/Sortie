use gpui::{TestAppContext, VisualTestContext};

use super::{Fixture, open_window};

#[gpui::test]
fn arrow_keys_move_selection(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg", "c.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    let name = |vcx: &mut VisualTestContext| {
        list.read_with(vcx, |list, _| {
            list.selected()
                .map(|row| row.entry.name_lossy().into_owned())
        })
    };
    let first = name(vcx);
    vcx.simulate_keystrokes("down");
    let after_down = name(vcx);
    assert_ne!(first, after_down, "down should move the selection");
    vcx.simulate_keystrokes("up");
    assert_eq!(name(vcx), first, "up should move back");
    vcx.simulate_keystrokes("shift-down");
    assert!(
        list.read_with(vcx, |list, _| list.selection_summary().count >= 2),
        "shift-down should extend the selection"
    );
}
