use gpui::{
    Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollDelta,
    ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
};
use sortie_core::{Filter, SortKey};

use super::{Fixture, open_window, settle};
use crate::SortieWindow;
use crate::file_list::FileListView;

fn centre(vcx: &mut VisualTestContext, selector: &'static str) -> Point<Pixels> {
    vcx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is laid out"))
        .center()
}

fn click(vcx: &mut VisualTestContext, selector: &'static str) {
    let position = centre(vcx, selector);
    vcx.simulate_click(position, Modifiers::none());
    settle(vcx);
}

fn double_click(vcx: &mut VisualTestContext, position: Point<Pixels>) {
    for click_count in 1..=2 {
        vcx.simulate_event(MouseDownEvent {
            position,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count,
            first_mouse: false,
        });
        vcx.simulate_event(MouseUpEvent {
            position,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count,
        });
        settle(vcx);
    }
}

fn file_list(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> Entity<FileListView> {
    view.read_with(vcx, |this, _| this.list().clone())
}

fn position(list: &Entity<FileListView>, vcx: &mut VisualTestContext) -> Option<usize> {
    list.read_with(vcx, |list, _| list.position())
}

fn selected_tags(list: &Entity<FileListView>, vcx: &mut VisualTestContext) -> usize {
    list.read_with(vcx, |list, _| {
        list.selected().map_or(0, |row| row.tags.len())
    })
}

fn type_tag(vcx: &mut VisualTestContext, name: &str) {
    vcx.simulate_keystrokes("t");
    vcx.simulate_input(name);
    vcx.simulate_keystrokes("enter");
    settle(vcx);
}

fn open_long_filmstrip<'a>(
    cx: &'a mut TestAppContext,
    fx: &Fixture,
) -> (Entity<FileListView>, &'a mut VisualTestContext) {
    let (view, vcx) = open_window(cx, fx);
    vcx.simulate_resize(size(px(1200.), px(780.)));
    settle(vcx);
    vcx.simulate_keystrokes(&["right"; 20].join(" "));
    settle(vcx);
    let list = file_list(&view, vcx);
    assert_eq!(position(&list, vcx), Some(20));
    (list, vcx)
}

fn forty_files() -> Fixture {
    let names: Vec<String> = (0..40).map(|ix| format!("{ix:02}.jpg")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    Fixture::new(&names)
}

#[gpui::test]
fn undo_works_right_after_adding_a_tag(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = file_list(&view, vcx);
    type_tag(vcx, "beach");
    assert_eq!(selected_tags(&list, vcx), 1);
    vcx.simulate_keystrokes("secondary-z");
    settle(vcx);
    assert_eq!(selected_tags(&list, vcx), 0);
}

#[gpui::test]
fn undo_leaves_files_alone_while_a_tag_is_being_typed(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = file_list(&view, vcx);
    type_tag(vcx, "beach");
    vcx.simulate_input("sun");
    vcx.simulate_keystrokes("secondary-z");
    settle(vcx);
    assert_eq!(selected_tags(&list, vcx), 1);
}

#[gpui::test]
fn suggestions_show_only_while_typing(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = file_list(&view, vcx);
    type_tag(vcx, "beach");
    assert!(vcx.debug_bounds("chip-beach").is_some());
    assert!(vcx.debug_bounds("tag-suggestions").is_none());
    vcx.simulate_keystrokes("escape down t down enter");
    settle(vcx);
    assert_eq!(selected_tags(&list, vcx), 0);
    vcx.simulate_input("be");
    settle(vcx);
    assert!(vcx.debug_bounds("tag-suggestions").is_some());
    vcx.simulate_keystrokes("down enter");
    settle(vcx);
    assert_eq!(selected_tags(&list, vcx), 1);
    assert!(vcx.debug_bounds("tag-suggestions").is_none());
}

#[gpui::test]
fn every_tag_of_a_selection_can_be_scrolled_into_view(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    vcx.simulate_resize(size(px(900.), px(420.)));
    vcx.simulate_keystrokes("shift-right");
    file_list(&view, vcx).update(vcx, |list, cx| {
        list.edit_selection(cx, |session, rows| {
            (0..60)
                .map(|ix| {
                    session
                        .add_tag_many(rows, &format!("holiday-{ix:02}"))
                        .expect("valid tag")
                })
                .sum()
        })
    });
    settle(vcx);
    let below = centre(vcx, "chip-holiday-59");
    assert!(below.y > px(420.));
    let panel = vcx.debug_bounds("file-info").expect("panel body is shown");
    assert!(panel.bottom() <= px(420.));
    vcx.simulate_event(ScrollEvent {
        position: panel.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-5000.))),
        ..Default::default()
    });
    settle(vcx);
    let last = vcx
        .debug_bounds("chip-holiday-59")
        .expect("last chip is laid out");
    assert!(last.top() >= panel.top());
    assert!(last.bottom() <= panel.bottom());
}

#[gpui::test]
fn active_tag_filter_stays_visible_without_tagged_files(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = file_list(&view, vcx);
    settle(vcx);
    click(vcx, "toggle-filters");
    assert!(vcx.debug_bounds("filter-tag-any").is_none());
    let beach = Filter::default().with_tag(Some("beach".to_string()));
    view.update(vcx, |this, cx| this.set_filter(beach, cx));
    settle(vcx);
    assert_eq!(list.read_with(vcx, |list, _| list.visible_count()), 0);
    assert!(vcx.debug_bounds("filter-tag-named-beach").is_some());
    click(vcx, "filter-tag-any");
    assert_eq!(list.read_with(vcx, |list, _| list.visible_count()), 2);
}

#[gpui::test]
fn a_tag_named_any_can_be_filtered(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = file_list(&view, vcx);
    type_tag(vcx, "Any");
    vcx.simulate_keystrokes("escape");
    click(vcx, "toggle-filters");
    click(vcx, "filter-tag-named-Any");
    assert_eq!(list.read_with(vcx, |list, _| list.visible_count()), 1);
}

#[gpui::test]
fn double_clicking_the_filmstrip_keeps_the_clicked_photo(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (list, vcx) = open_long_filmstrip(cx, &fx);
    let tile = centre(vcx, "film-22");
    double_click(vcx, tile);
    assert_eq!(position(&list, vcx), Some(22));
    assert_eq!(centre(vcx, "film-22"), tile);
}

#[gpui::test]
fn ctrl_and_shift_clicks_do_not_move_the_filmstrip(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (list, vcx) = open_long_filmstrip(cx, &fx);
    let tile = centre(vcx, "film-22");
    let secondary = vcx.update(|_, cx| Modifiers::secondary_key(cx));
    vcx.simulate_click(tile, secondary);
    settle(vcx);
    assert_eq!(centre(vcx, "film-22"), tile);
    let earlier = centre(vcx, "film-18");
    vcx.simulate_click(earlier, Modifiers::shift());
    settle(vcx);
    assert_eq!(centre(vcx, "film-22"), tile);
    assert!(list.read_with(vcx, |list, _| list.selection_summary().count) > 1);
}

#[gpui::test]
fn arrow_keys_centre_the_filmstrip_again_after_a_click(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (list, vcx) = open_long_filmstrip(cx, &fx);
    let middle = centre(vcx, "film-20");
    click(vcx, "film-22");
    vcx.simulate_keystrokes("right");
    settle(vcx);
    assert_eq!(position(&list, vcx), Some(23));
    assert_eq!(centre(vcx, "film-23"), middle);
}

#[gpui::test]
fn mixed_values_are_named_in_the_decision_bar(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg", "c.jpg"]);
    let (_view, vcx) = open_window(cx, &fx);
    vcx.simulate_keystrokes("6 5 x up up");
    settle(vcx);
    let notes = ["mixed-decision", "mixed-rating", "mixed-label"];
    for note in notes {
        assert!(vcx.debug_bounds(note).is_none(), "{note} on one file");
    }
    vcx.simulate_keystrokes("shift-right");
    settle(vcx);
    for note in notes {
        assert!(vcx.debug_bounds(note).is_some(), "{note} on two files");
    }
}

#[gpui::test]
fn a_filter_with_matches_selects_a_file_after_an_empty_one(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    let list = file_list(&view, vcx);
    let selected =
        |vcx: &mut VisualTestContext| list.read_with(vcx, |list, _| list.selected_path());

    click(vcx, "count-keep");
    assert_eq!(selected(vcx), None);
    assert!(vcx.debug_bounds("film-0").is_none());
    click(vcx, "count-all");
    assert_eq!(selected(vcx), Some(fx.photos.join("a.jpg")));
    assert!(vcx.debug_bounds("film-0").is_some());

    vcx.simulate_keystrokes("p");
    settle(vcx);
    click(vcx, "count-reject");
    assert_eq!(selected(vcx), None);
    click(vcx, "count-undecided");
    assert_eq!(selected(vcx), Some(fx.photos.join("b.jpg")));
    assert!(vcx.debug_bounds("film-0").is_some());
}

fn add_tags(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext, names: &[String]) {
    file_list(view, vcx).update(vcx, |list, cx| {
        list.edit_selection(cx, |session, rows| {
            names
                .iter()
                .map(|name| session.add_tag_many(rows, name).expect("valid tag"))
                .sum()
        })
    });
    settle(vcx);
}

#[gpui::test]
fn a_long_suggestion_wraps_inside_the_popup(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    add_tags(&view, vcx, &["zoo".into(), "zebra ".repeat(9) + "end"]);
    vcx.simulate_keystrokes("down t");
    vcx.simulate_input("z");
    settle(vcx);
    let short = vcx
        .debug_bounds("suggestion-zoo")
        .expect("short tag is suggested");
    let long = vcx
        .debug_bounds("suggestion-zebra zebra zebra zebra zebra zebra zebra zebra zebra end")
        .expect("long tag is suggested");
    assert!(long.size.height > short.size.height);
}

#[gpui::test]
fn clicking_the_suggestion_popup_edge_leaves_tags_alone(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let list = file_list(&view, vcx);
    let mut names: Vec<String> = (0..20).map(|ix| format!("holiday-{ix:02}")).collect();
    names.push("zoo".into());
    add_tags(&view, vcx, &names);
    vcx.simulate_keystrokes("t");
    vcx.simulate_input("z");
    settle(vcx);
    let before = selected_tags(&list, vcx);
    let popup = vcx
        .debug_bounds("tag-suggestions")
        .expect("suggestions are shown");
    let mut x = popup.left() + px(2.);
    while x < popup.right() {
        vcx.simulate_click(point(x, popup.bottom() - px(3.)), Modifiers::none());
        settle(vcx);
        x += px(4.);
    }
    assert_eq!(selected_tags(&list, vcx), before);
    assert!(vcx.debug_bounds("tag-suggestions").is_some());
}

#[gpui::test]
fn filmstrip_marks_each_side_that_hides_files(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (_list, vcx) = open_long_filmstrip(cx, &fx);
    let before = vcx.debug_bounds("film-before").expect("left is marked");
    let after = vcx.debug_bounds("film-after").expect("right is marked");
    let current = vcx.debug_bounds("film-20").expect("current tile is shown");
    assert!(before.left() >= px(0.));
    assert!(before.right() <= current.left());
    assert!(current.right() <= after.left());
    vcx.simulate_keystrokes(&["right"; 19].join(" "));
    settle(vcx);
    assert!(vcx.debug_bounds("film-39").is_some());
    assert!(vcx.debug_bounds("film-before").is_some());
    assert!(vcx.debug_bounds("film-after").is_none());
    let last = centre(vcx, "film-39");
    click(vcx, "film-after-unavailable");
    assert_eq!(centre(vcx, "film-39"), last);
    vcx.simulate_keystrokes(&["left"; 39].join(" "));
    settle(vcx);
    assert!(vcx.debug_bounds("film-0").is_some());
    assert!(vcx.debug_bounds("film-before").is_none());
    assert!(vcx.debug_bounds("film-before-unavailable").is_some());
    assert!(vcx.debug_bounds("film-after").is_some());
}

#[gpui::test]
fn filmstrip_has_no_marks_when_every_file_fits(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (_view, vcx) = open_window(cx, &fx);
    vcx.simulate_resize(size(px(1200.), px(780.)));
    settle(vcx);
    assert!(vcx.debug_bounds("film-1").is_some());
    for arrow in ["film-before", "film-after"] {
        assert!(vcx.debug_bounds(arrow).is_none());
    }
    for arrow in ["film-before-unavailable", "film-after-unavailable"] {
        assert!(vcx.debug_bounds(arrow).is_none());
    }
}

#[gpui::test]
fn filmstrip_arrows_browse_without_changing_the_photo(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (list, vcx) = open_long_filmstrip(cx, &fx);
    for _ in 0..5 {
        if vcx.debug_bounds("film-after").is_some() {
            click(vcx, "film-after");
        }
    }
    assert!(vcx.debug_bounds("film-39").is_some());
    assert!(vcx.debug_bounds("film-after").is_none());
    assert!(vcx.debug_bounds("film-20").is_none());
    assert_eq!(position(&list, vcx), Some(20));
    for _ in 0..8 {
        if vcx.debug_bounds("film-before").is_some() {
            click(vcx, "film-before");
        }
    }
    assert!(vcx.debug_bounds("film-0").is_some());
    assert!(vcx.debug_bounds("film-before").is_none());
    assert_eq!(position(&list, vcx), Some(20));
}

#[gpui::test]
fn filmstrip_stays_put_when_a_browsed_photo_is_clicked(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (list, vcx) = open_long_filmstrip(cx, &fx);
    for _ in 0..5 {
        if vcx.debug_bounds("film-after").is_some() {
            click(vcx, "film-after");
        }
    }
    let tile = centre(vcx, "film-38");
    click(vcx, "film-38");
    assert_eq!(position(&list, vcx), Some(38));
    assert_eq!(centre(vcx, "film-38"), tile);
}

#[gpui::test]
fn arrow_keys_bring_a_browsed_filmstrip_back_to_the_photo(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (list, vcx) = open_long_filmstrip(cx, &fx);
    click(vcx, "film-after");
    click(vcx, "film-after");
    assert!(vcx.debug_bounds("film-20").is_none());
    vcx.simulate_keystrokes("right");
    settle(vcx);
    assert_eq!(position(&list, vcx), Some(21));
    assert!(vcx.debug_bounds("film-21").is_some());
}

fn scroll_filmstrip(vcx: &mut VisualTestContext, over: &'static str, delta: ScrollDelta) {
    let position = centre(vcx, over);
    vcx.simulate_event(ScrollEvent {
        position,
        delta,
        ..Default::default()
    });
    settle(vcx);
}

#[gpui::test]
fn mouse_wheel_scrolls_the_filmstrip_and_keeps_the_photo(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (list, vcx) = open_long_filmstrip(cx, &fx);
    let middle = centre(vcx, "film-20");
    scroll_filmstrip(vcx, "film-20", ScrollDelta::Lines(point(0., -3.)));
    assert_eq!(centre(vcx, "film-23"), middle);
    scroll_filmstrip(vcx, "film-23", ScrollDelta::Lines(point(0., 3.)));
    assert_eq!(centre(vcx, "film-20"), middle);
    scroll_filmstrip(vcx, "film-20", ScrollDelta::Lines(point(0., -100.)));
    assert!(vcx.debug_bounds("film-39").is_some());
    assert!(vcx.debug_bounds("film-after").is_none());
    scroll_filmstrip(vcx, "film-39", ScrollDelta::Lines(point(0., 100.)));
    assert!(vcx.debug_bounds("film-0").is_some());
    assert!(vcx.debug_bounds("film-before").is_none());
    assert_eq!(position(&list, vcx), Some(20));
}

#[gpui::test]
fn small_trackpad_scrolls_add_up_to_one_tile(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (_list, vcx) = open_long_filmstrip(cx, &fx);
    let middle = centre(vcx, "film-20");
    let nudge = ScrollDelta::Pixels(point(px(-60.), px(0.)));
    scroll_filmstrip(vcx, "film-20", nudge);
    assert_eq!(centre(vcx, "film-20"), middle);
    scroll_filmstrip(vcx, "film-20", nudge);
    assert_eq!(centre(vcx, "film-21"), middle);
}

fn swipe(vcx: &mut VisualTestContext, over: &'static str, across: f32) {
    scroll_filmstrip(vcx, over, ScrollDelta::Pixels(point(px(across), px(0.))));
}

#[gpui::test]
fn swiping_past_the_end_does_not_delay_the_way_back(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (_list, vcx) = open_long_filmstrip(cx, &fx);
    scroll_filmstrip(vcx, "film-20", ScrollDelta::Lines(point(0., -100.)));
    swipe(vcx, "film-39", -90.);
    assert!(vcx.debug_bounds("film-39").is_some());
    swipe(vcx, "film-38", 104.);
    assert!(vcx.debug_bounds("film-39").is_none());
    assert!(vcx.debug_bounds("film-38").is_some());
}

#[gpui::test]
fn moving_to_another_photo_forgets_a_partial_swipe(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (_list, vcx) = open_long_filmstrip(cx, &fx);
    let middle = centre(vcx, "film-20");
    swipe(vcx, "film-20", -100.);
    vcx.simulate_keystrokes("right");
    settle(vcx);
    assert_eq!(centre(vcx, "film-21"), middle);
    swipe(vcx, "film-21", -5.);
    assert_eq!(centre(vcx, "film-21"), middle);
}

#[gpui::test]
fn tagging_the_open_photo_keeps_the_browsed_place(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (list, vcx) = open_long_filmstrip(cx, &fx);
    scroll_filmstrip(vcx, "film-20", ScrollDelta::Lines(point(0., -100.)));
    let last = centre(vcx, "film-39");
    type_tag(vcx, "beach");
    assert_eq!(selected_tags(&list, vcx), 1);
    assert_eq!(position(&list, vcx), Some(20));
    assert_eq!(centre(vcx, "film-39"), last);
}

#[gpui::test]
fn sorting_brings_a_browsed_filmstrip_back_to_the_photo(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (list, vcx) = open_long_filmstrip(cx, &fx);
    scroll_filmstrip(vcx, "film-20", ScrollDelta::Lines(point(0., -100.)));
    assert!(vcx.debug_bounds("film-20").is_none());
    list.update(vcx, |list, cx| list.sort_by(SortKey::Name, cx));
    settle(vcx);
    assert_eq!(position(&list, vcx), Some(19));
    assert!(vcx.debug_bounds("film-19").is_some());
}

#[gpui::test]
fn filmstrip_arrow_works_when_the_strip_is_narrower_than_a_tile(cx: &mut TestAppContext) {
    let fx = forty_files();
    let (list, vcx) = open_long_filmstrip(cx, &fx);
    vcx.simulate_resize(size(px(410.), px(780.)));
    settle(vcx);
    click(vcx, "film-before");
    assert_eq!(position(&list, vcx), Some(20));
    assert!(vcx.debug_bounds("film-19").is_some());
    assert!(vcx.debug_bounds("film-20").is_none());
}
