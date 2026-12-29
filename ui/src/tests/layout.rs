use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use sortie_core::{Common, Decision, Label, Rating};

use super::{Fixture, open_window, settle};
use crate::SortieWindow;
use crate::file_list::{ListColumns, ViewMode};
use crate::theme::Mode;

const FILES: [&str; 4] = ["a.jpg", "b.jpg", "c.jpg", "d.jpg"];

fn click(vcx: &mut VisualTestContext, selector: &'static str) {
    let bounds = vcx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is laid out"));
    vcx.simulate_click(bounds.center(), Modifiers::none());
    settle(vcx);
}

fn mode(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> ViewMode {
    view.read_with(vcx, |this, cx| this.list().read(cx).view_mode())
}

fn position(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> Option<usize> {
    view.read_with(vcx, |this, cx| this.list().read(cx).position())
}

fn state(
    view: &Entity<SortieWindow>,
    vcx: &mut VisualTestContext,
    row: usize,
) -> (Decision, u8, Label) {
    view.read_with(vcx, |this, cx| {
        let row = &this.list().read(cx).session().rows()[row];
        (row.decision, row.rating.stars(), row.label)
    })
}

#[gpui::test]
fn rating_keeps_the_file_and_moves_on(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    vcx.simulate_keystrokes("4");
    assert_eq!(state(&view, vcx, 0), (Decision::Keep, 4, Label::None));
    assert_eq!(state(&view, vcx, 1), (Decision::Undecided, 0, Label::None));
    assert_eq!(position(&view, vcx), Some(1));
}

#[gpui::test]
fn rating_a_rejected_file_leaves_it_rejected(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    vcx.simulate_keystrokes("x up 2");
    assert_eq!(state(&view, vcx, 0), (Decision::Reject, 2, Label::None));
}

#[gpui::test]
fn clearing_a_rating_stays_on_the_file(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    vcx.simulate_keystrokes("3 up 0");
    assert_eq!(state(&view, vcx, 0), (Decision::Keep, 0, Label::None));
    assert_eq!(position(&view, vcx), Some(0));
}

#[gpui::test]
fn rating_a_selection_keeps_every_file_in_it(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    vcx.simulate_keystrokes("shift-right shift-right 5");
    let summary = view.read_with(vcx, |this, cx| this.list().read(cx).selection_summary());
    assert_eq!(summary.count, 3);
    assert_eq!(summary.decision, Common::Same(Decision::Keep));
    assert_eq!(
        summary.rating,
        Common::Same(Rating::new(5).expect("valid rating"))
    );
}

#[gpui::test]
fn decision_bar_marks_with_the_mouse(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    click(vcx, "label-0");
    click(vcx, "mark-reject");
    click(vcx, "rate-3");
    assert_eq!(state(&view, vcx, 0), (Decision::Reject, 0, Label::Red));
    assert_eq!(state(&view, vcx, 1), (Decision::Keep, 3, Label::None));
}

#[gpui::test]
fn view_switch_and_keys_change_the_view(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    assert_eq!(mode(&view, vcx), ViewMode::Photo);
    vcx.simulate_keystrokes("g");
    assert_eq!(mode(&view, vcx), ViewMode::Grid);
    vcx.simulate_keystrokes("enter");
    assert_eq!(mode(&view, vcx), ViewMode::Photo);
    click(vcx, "view-list");
    assert_eq!(mode(&view, vcx), ViewMode::List);
    click(vcx, "view-photo");
    assert_eq!(mode(&view, vcx), ViewMode::Photo);
}

#[gpui::test]
fn filmstrip_click_selects_that_file(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    click(vcx, "film-2");
    assert_eq!(position(&view, vcx), Some(2));
}

#[gpui::test]
fn progress_counts_filter_by_decision(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    vcx.simulate_keystrokes("p");
    settle(vcx);
    click(vcx, "count-keep");
    let shown = |vcx: &mut VisualTestContext| {
        view.read_with(vcx, |this, cx| this.list().read(cx).visible_count())
    };
    assert_eq!(shown(vcx), 1);
    click(vcx, "count-all");
    assert_eq!(shown(vcx), 4);
}

#[gpui::test]
fn filter_row_opens_filters_and_clears(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    vcx.simulate_keystrokes("4");
    settle(vcx);
    assert!(vcx.debug_bounds("filter-rating-4").is_none());
    click(vcx, "toggle-filters");
    click(vcx, "filter-rating-4");
    assert_eq!(
        view.read_with(vcx, |this, cx| this.list().read(cx).visible_count()),
        1
    );
    click(vcx, "filter-clear");
    assert_eq!(
        view.read_with(vcx, |this, cx| this.list().read(cx).visible_count()),
        4
    );
}

#[gpui::test]
fn process_help_and_theme_have_buttons(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    let before = vcx.update(|_, cx| Mode::current(cx));
    click(vcx, "toggle-theme");
    assert_ne!(vcx.update(|_, cx| Mode::current(cx)), before);
    click(vcx, "open-help");
    assert!(view.read_with(vcx, |this, _| this.shortcut_help));
    vcx.simulate_keystrokes("escape");
    settle(vcx);
    click(vcx, "open-process");
    assert!(view.read_with(vcx, |this, _| this.process.is_some()));
}

#[gpui::test]
fn top_bar_controls_share_one_height(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (_view, vcx) = open_window(cx, &fx);
    vcx.simulate_resize(size(px(1200.), px(780.)));
    settle(vcx);
    let progress = vcx.debug_bounds("progress").expect("progress is shown");
    for selector in ["folder-menu-button", "toggle-filters", "open-process"] {
        let control = vcx.debug_bounds(selector).expect("control is shown");
        assert_eq!(control.top(), progress.top(), "{selector}");
        assert_eq!(control.bottom(), progress.bottom(), "{selector}");
    }
}

#[gpui::test]
fn top_bar_groups_filters_views_and_options(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (_view, vcx) = open_window(cx, &fx);
    vcx.simulate_resize(size(px(1200.), px(780.)));
    settle(vcx);
    let order = [
        "folder-menu-button",
        "progress",
        "toggle-filters",
        "view-photo",
        "view-grid",
        "view-list",
        "open-process",
        "toggle-theme",
        "open-help",
    ];
    let bounds = order.map(|selector| vcx.debug_bounds(selector).expect("control is shown"));
    for pair in bounds.windows(2) {
        assert!(pair[0].right() <= pair[1].left());
    }
}

#[gpui::test]
fn file_info_stays_inside_a_short_window(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (_view, vcx) = open_window(cx, &fx);
    vcx.simulate_resize(size(px(900.), px(420.)));
    settle(vcx);
    click(vcx, "toggle-details");
    let info = vcx.debug_bounds("file-info").expect("file info is shown");
    assert!(info.bottom_right().y <= px(420.));
}

#[gpui::test]
fn filmstrip_refits_as_soon_as_the_window_shrinks(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (_view, vcx) = open_window(cx, &fx);
    settle(vcx);
    assert!(vcx.debug_bounds("film-3").is_some());
    vcx.simulate_resize(size(px(560.), px(600.)));
    vcx.run_until_parked();
    let first = vcx.debug_bounds("film-0").expect("first tile is shown");
    assert!(first.left() >= px(0.));
    assert!(vcx.debug_bounds("film-3").is_none());
}

#[gpui::test]
fn fitted_photo_refits_as_soon_as_the_window_shrinks(cx: &mut TestAppContext) {
    let fx = Fixture::new(&[]);
    image::RgbaImage::from_pixel(1600, 800, image::Rgba([90, 120, 150, 255]))
        .save(fx.photos.join("wide.png"))
        .expect("write png");
    let (_view, vcx) = open_window(cx, &fx);
    vcx.simulate_resize(size(px(1200.), px(780.)));
    settle(vcx);
    vcx.simulate_resize(size(px(800.), px(600.)));
    vcx.run_until_parked();
    let photo = vcx.debug_bounds("viewer-photo").expect("photo is shown");
    let viewer = vcx.debug_bounds("viewer").expect("viewer is shown");
    assert!(photo.left() >= viewer.left() - px(1.));
    assert!(photo.right() <= viewer.right() + px(1.));
    assert!(photo.bottom() <= viewer.bottom() + px(1.));
}

#[gpui::test]
fn narrow_list_keeps_the_name_column(cx: &mut TestAppContext) {
    let fx = Fixture::new(&FILES);
    let (_view, vcx) = open_window(cx, &fx);
    vcx.simulate_resize(size(px(900.), px(600.)));
    settle(vcx);
    click(vcx, "view-list");
    let name = vcx.debug_bounds("header-Name").expect("name header");
    assert!(name.size.width >= px(160.));
    assert!(vcx.debug_bounds("header-Type").is_none());
}

#[test]
fn narrow_lists_drop_type_then_size_then_date() {
    let shown = |width| {
        let columns = ListColumns::for_width(Some(width));
        (columns.kind, columns.size, columns.modified)
    };
    assert_eq!(shown(1000.), (true, true, true));
    assert_eq!(shown(640.), (false, true, true));
    assert_eq!(shown(560.), (false, false, true));
    assert_eq!(shown(400.), (false, false, false));
}
