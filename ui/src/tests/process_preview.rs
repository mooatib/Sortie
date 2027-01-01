use std::fs;
#[cfg(target_os = "linux")]
use std::path::Path;
use std::path::{MAIN_SEPARATOR, PathBuf};

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use sortie_core::plan::PlanItem;
use sortie_core::{Label, Rating, TagSet};

use super::{Fixture, open_window, settle};
use crate::i18n::Language;
use crate::process_panel::ProcessPanel;

fn item(path: PathBuf) -> PlanItem {
    PlanItem {
        path,
        date: None,
        tags: TagSet::default(),
        rating: Rating::default(),
        label: Label::None,
    }
}

fn lines(panel: &Entity<ProcessPanel>, vcx: &mut VisualTestContext) -> Vec<String> {
    panel.read_with(vcx, |panel, _| panel.preview_lines(Language::En))
}

#[gpui::test]
fn preview_groups_relative_paths_by_destination_folder(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg", "c.jpg"]);
    fs::create_dir_all(&fx.out).expect("out dir");
    let (view, vcx) = open_window(cx, &fx);

    vcx.simulate_keystrokes("x");
    vcx.simulate_keystrokes("p");
    vcx.simulate_keystrokes("p");
    settle(vcx);
    vcx.simulate_keystrokes("secondary-e");
    settle(vcx);
    let choose = vcx
        .debug_bounds("process-choose-target")
        .expect("choose-target button is laid out");
    vcx.simulate_click(choose.center(), Modifiers::none());
    settle(vcx);
    let out = fx.out.clone();
    vcx.simulate_path_prompt_response(move |_| Some(vec![out]));
    settle(vcx);

    let panel = view
        .read_with(vcx, |this, _| this.process.as_ref().cloned())
        .expect("panel is open");
    let shown = lines(&panel, vcx);
    let dated = shown
        .iter()
        .position(|line| line.starts_with("In target folder: "))
        .expect("kept files are grouped under the target folder");

    assert!(shown.contains(&"In source folder: _rejected (1 file)".to_string()));
    assert!(shown.contains(&format!("a.jpg -> _rejected{MAIN_SEPARATOR}a.jpg")));
    assert!(shown[dated].ends_with("(2 files)"));
    let folder = shown[dated]
        .strip_prefix("In target folder: ")
        .and_then(|heading| heading.strip_suffix(" (2 files)"))
        .expect("heading names the dated folder");
    assert_eq!(
        shown[dated + 1],
        format!("b.jpg -> {folder}{MAIN_SEPARATOR}b.jpg")
    );
    assert_eq!(
        shown[dated + 2],
        format!("c.jpg -> {folder}{MAIN_SEPARATOR}c.jpg")
    );
    assert_eq!(shown.len(), 5);
    let base = fx.photos.parent().expect("fixture has a parent");
    let base = base.display().to_string();
    assert!(shown.iter().all(|line| !line.contains(&base)));
    assert!(vcx.debug_bounds("process-row-0").is_some());
    assert!(vcx.debug_bounds("process-row-4").is_some());
}

#[gpui::test]
fn preview_of_organize_in_place_is_relative_to_the_source(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    fs::create_dir_all(&fx.out).expect("out dir");
    let (view, vcx) = open_window(cx, &fx);

    vcx.simulate_keystrokes("secondary-a");
    vcx.simulate_keystrokes("p");
    settle(vcx);
    vcx.simulate_keystrokes("secondary-e");
    settle(vcx);
    let in_place = vcx
        .debug_bounds("process-strategy-in-place")
        .expect("in-place strategy button is laid out");
    vcx.simulate_click(in_place.center(), Modifiers::none());
    settle(vcx);

    let panel = view
        .read_with(vcx, |this, _| this.process.as_ref().cloned())
        .expect("panel is open");
    let shown = lines(&panel, vcx);
    assert_eq!(shown.len(), 2);
    assert!(shown[0].starts_with("In source folder"), "{shown:?}");
    assert!(shown[1].starts_with("a.jpg -> "), "{shown:?}");
    assert!(
        shown[1].ends_with(&format!("{MAIN_SEPARATOR}a.jpg")),
        "{shown:?}"
    );
}

#[gpui::test]
fn source_outside_the_folder_is_shown_in_full(cx: &mut TestAppContext) {
    let fx = Fixture::new(&[]);
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let stray = elsewhere.path().join("stray.jpg");
    fs::write(&stray, b"x").expect("write stray");
    let root = fx.photos.clone();
    let rejects = vec![item(stray.clone())];
    let (panel, vcx) =
        cx.add_window_view(|_window, cx| ProcessPanel::new(root, Vec::new(), rejects, None, cx));
    settle(vcx);

    assert_eq!(
        lines(&panel, vcx),
        [
            "In source folder: _rejected (1 file)".to_string(),
            format!("{} -> _rejected{MAIN_SEPARATOR}stray.jpg", stray.display()),
        ]
    );
}

#[gpui::test]
fn large_plans_only_lay_out_visible_rows(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..500).map(|index| format!("{index:04}.jpg")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let fx = Fixture::new(&names);
    let root = fx.photos.clone();
    let rejects = names.iter().map(|name| item(root.join(name))).collect();
    let (panel, vcx) =
        cx.add_window_view(|_window, cx| ProcessPanel::new(root, Vec::new(), rejects, None, cx));
    settle(vcx);

    assert_eq!(lines(&panel, vcx).len(), 501);
    assert!(vcx.debug_bounds("process-row-0").is_some());
    assert!(vcx.debug_bounds("process-row-500").is_none());
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn non_utf8_names_are_previewed(cx: &mut TestAppContext) {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let fx = Fixture::new(&[]);
    let odd = fx.photos.join(Path::new(OsStr::from_bytes(b"caf\xe9.jpg")));
    fs::write(&odd, b"x").expect("write photo");
    let root = fx.photos.clone();
    let rejects = vec![item(odd)];
    let (panel, vcx) =
        cx.add_window_view(|_window, cx| ProcessPanel::new(root, Vec::new(), rejects, None, cx));
    settle(vcx);

    assert_eq!(
        lines(&panel, vcx)[1],
        "caf\u{fffd}.jpg -> _rejected/caf\u{fffd}.jpg"
    );
}
