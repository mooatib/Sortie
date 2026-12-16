use gpui::TestAppContext;

use super::{Fixture, open_window};

#[gpui::test]
fn shortcut_help_toggles_and_blocks_browsing(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg", "c.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    vcx.simulate_keystrokes("down");
    vcx.run_until_parked();
    let before = list.read_with(vcx, |list, _| list.selected_path());

    vcx.simulate_keystrokes("?");
    vcx.run_until_parked();
    assert!(view.read_with(vcx, |this, _| this.shortcut_help_open()));

    vcx.simulate_keystrokes("down");
    vcx.run_until_parked();
    assert_eq!(list.read_with(vcx, |list, _| list.selected_path()), before);

    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    assert!(!view.read_with(vcx, |this, _| this.shortcut_help_open()));
    vcx.simulate_keystrokes("down");
    vcx.run_until_parked();
    assert_ne!(list.read_with(vcx, |list, _| list.selected_path()), before);
}

#[gpui::test]
fn process_panel_opens_and_escape_closes(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    vcx.simulate_keystrokes("secondary-e");
    vcx.run_until_parked();
    assert!(view.read_with(vcx, |this, _| this.process().is_some()));

    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    assert!(view.read_with(vcx, |this, _| this.process().is_none()));
}
