use gpui::TestAppContext;
use sortie_core::SortKey;

use super::{Fixture, open_window};
use crate::file_list::ViewMode;

#[gpui::test]
fn grid_header_has_type_sort(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    list.update(vcx, |list, cx| list.toggle_view_mode(cx));
    vcx.run_until_parked();
    assert_eq!(list.read_with(vcx, |l, _| l.view_mode()), ViewMode::Grid);
    for label in ["Name", "Size", "Type", "Modified (UTC)"] {
        let selector: &'static str = Box::leak(format!("header-{label}").into_boxed_str());
        assert!(
            vcx.debug_bounds(selector).is_some(),
            "grid header should show {label}"
        );
    }
    let bounds = vcx
        .debug_bounds("header-Type")
        .expect("type header was just asserted to exist");
    vcx.simulate_click(bounds.center(), gpui::Modifiers::none());
    let (key, _) = list.read_with(vcx, |l, _| l.sort_state());
    assert_eq!(key, SortKey::Type);
}
