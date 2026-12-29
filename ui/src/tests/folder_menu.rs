use std::fs;
use std::path::PathBuf;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px};

use super::{Fixture, open_window, settle};
use crate::SortieWindow;

fn click(vcx: &mut VisualTestContext, selector: &'static str) {
    let bounds = vcx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is laid out"));
    vcx.simulate_click(bounds.center(), Modifiers::none());
    settle(vcx);
}

fn sibling_folder(fx: &Fixture, name: &str, files: &[&str]) -> PathBuf {
    let folder = fx.photos.with_file_name(name);
    fs::create_dir_all(&folder).expect("create folder");
    for file in files {
        fs::write(folder.join(file), b"not really a jpeg").expect("write photo");
    }
    folder
}

fn open(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext, folder: PathBuf) {
    view.update(vcx, |this, cx| this.open_path(folder, cx));
    settle(vcx);
}

fn current(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> Option<PathBuf> {
    view.read_with(vcx, |this, _| this.folder().cloned())
}

fn total(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> usize {
    view.read_with(vcx, |this, cx| this.list().read(cx).session().rows().len())
}

fn is_open(vcx: &mut VisualTestContext) -> bool {
    vcx.debug_bounds("folder-menu").is_some()
}

#[gpui::test]
fn clicking_a_recent_folder_opens_it(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let other = sibling_folder(&fx, "other", &["b.jpg", "c.jpg"]);
    settle(vcx);
    open(&view, vcx, other.clone());
    click(vcx, "folder-menu-button");
    assert!(vcx.debug_bounds("recent-folder-other").is_none());
    click(vcx, "recent-folder-photos");
    assert_eq!(current(&view, vcx), Some(fx.photos.clone()));
    assert_eq!(total(&view, vcx), 1);
    assert!(!is_open(vcx));
    click(vcx, "folder-menu-button");
    assert!(vcx.debug_bounds("recent-folder-photos").is_none());
    assert!(vcx.debug_bounds("recent-folder-other").is_some());
}

#[gpui::test]
fn recent_folder_can_be_chosen_with_the_keyboard(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let other = sibling_folder(&fx, "other", &["b.jpg", "c.jpg"]);
    settle(vcx);
    open(&view, vcx, other);
    vcx.simulate_keystrokes("o");
    settle(vcx);
    vcx.simulate_keystrokes("up enter");
    settle(vcx);
    assert_eq!(current(&view, vcx), Some(fx.photos.clone()));
    assert!(!is_open(vcx));
}

#[gpui::test]
fn subfolders_option_rescans_and_leaves_the_menu_open(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let nested = fx.photos.join("nested");
    fs::create_dir(&nested).expect("nested folder");
    fs::write(nested.join("b.jpg"), b"not really a jpeg").expect("nested photo");
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    assert_eq!(total(&view, vcx), 1);
    click(vcx, "toggle-filters");
    assert!(vcx.debug_bounds("toggle-subfolders").is_none());
    click(vcx, "folder-menu-button");
    click(vcx, "toggle-subfolders");
    assert_eq!(total(&view, vcx), 2);
    assert!(is_open(vcx));
    vcx.simulate_keystrokes("down down enter");
    settle(vcx);
    assert_eq!(total(&view, vcx), 1);
}

#[gpui::test]
fn menu_closes_with_escape_the_button_or_a_click_elsewhere(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    settle(vcx);
    let list = view.read_with(vcx, |this, _| this.list().clone());
    let before = list.read_with(vcx, |list, _| list.position());

    vcx.simulate_keystrokes("o");
    settle(vcx);
    assert!(vcx.debug_bounds("no-recent-folders").is_some());
    vcx.simulate_keystrokes("down escape");
    settle(vcx);
    assert!(!is_open(vcx));
    assert_eq!(list.read_with(vcx, |list, _| list.position()), before);

    click(vcx, "folder-menu-button");
    assert!(is_open(vcx));
    click(vcx, "folder-menu-button");
    assert!(!is_open(vcx));

    click(vcx, "folder-menu-button");
    let menu = vcx.debug_bounds("folder-menu").expect("menu is open");
    let outside = point(menu.right() + px(40.), menu.bottom() + px(40.));
    vcx.simulate_click(outside, Modifiers::none());
    settle(vcx);
    assert!(!is_open(vcx));
    vcx.simulate_keystrokes("down");
    settle(vcx);
    assert_ne!(list.read_with(vcx, |list, _| list.position()), before);
}

#[gpui::test]
fn browsing_from_the_menu_closes_it_and_opens_the_picked_folder(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    let other = sibling_folder(&fx, "other", &["b.jpg", "c.jpg"]);
    settle(vcx);
    for (keys, folder) in [
        ("o down enter", other),
        ("o secondary-o", fx.photos.clone()),
    ] {
        vcx.simulate_keystrokes(keys);
        settle(vcx);
        assert!(!is_open(vcx), "{keys}");
        assert!(vcx.did_prompt_for_paths(), "{keys}");
        let picked = folder.clone();
        vcx.simulate_path_prompt_response(move |_| Some(vec![picked]));
        settle(vcx);
        assert_eq!(current(&view, vcx), Some(folder), "{keys}");
    }
}
