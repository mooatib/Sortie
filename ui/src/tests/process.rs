use std::fs;
use std::path::Path;

use gpui::{Modifiers, TestAppContext};

use super::{Fixture, open_window, settle};

fn files_under(dir: &Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .flat_map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                files_under(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

fn jpgs_under(dir: &Path) -> usize {
    files_under(dir)
        .iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "jpg"))
        .count()
}

#[gpui::test]
fn escape_is_ignored_while_a_run_is_in_progress(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    fs::create_dir_all(&fx.out).expect("out dir");
    let (view, vcx) = open_window(cx, &fx);

    vcx.simulate_keystrokes("secondary-a");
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

    vcx.simulate_keystrokes("secondary-enter");
    let panel = view.read_with(vcx, |this, _| this.process.as_ref().cloned());
    let panel = panel.expect("panel is open");
    assert!(panel.read_with(vcx, |panel, _| panel.busy()));

    vcx.simulate_keystrokes("escape");
    let still_open = view.read_with(vcx, |this, _| this.process.as_ref().is_some());
    assert!(still_open, "escape must not close the panel mid-run");

    settle(vcx);
    assert_eq!(jpgs_under(&fx.out), 2, "the run must complete");
    assert!(!panel.read_with(vcx, |panel, _| panel.busy()));

    vcx.simulate_keystrokes("escape");
    let closed = view.read_with(vcx, |this, _| this.process.as_ref().is_none());
    assert!(closed, "escape closes the panel once the run is done");
}

#[gpui::test]
fn copy_run_then_undo(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    fs::create_dir_all(&fx.out).expect("out dir");
    let (_view, vcx) = open_window(cx, &fx);

    vcx.simulate_keystrokes("secondary-a");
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

    vcx.simulate_keystrokes("secondary-enter");
    settle(vcx);
    let copied = files_under(&fx.out).len();
    assert_eq!(jpgs_under(&fx.out), 2, "both kept files should be copied");
    assert_eq!(jpgs_under(&fx.photos), 2, "originals must stay in place");

    vcx.simulate_keystrokes("secondary-z");
    settle(vcx);
    assert_eq!(jpgs_under(&fx.out), 0, "undo should remove the copies");
    assert_eq!(
        files_under(&fx.bin).len(),
        copied,
        "undo should send every copied file to the bin"
    );
    assert_eq!(jpgs_under(&fx.photos), 2, "originals must stay in place");
}

#[gpui::test]
fn move_run_and_undo_refresh_the_grid(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    assert_eq!(visible(&view, vcx), 2);

    vcx.simulate_keystrokes("down");
    vcx.simulate_keystrokes("x");
    vcx.simulate_keystrokes("secondary-e");
    settle(vcx);

    vcx.simulate_keystrokes("secondary-enter");
    settle(vcx);
    assert_eq!(jpgs_under(&fx.photos), 2);
    assert!(fx.photos.join("_rejected").is_dir());
    assert_eq!(visible(&view, vcx), 1, "grid should drop the moved file");
    assert!(view.read_with(vcx, |this, _| this.process.as_ref().is_some()));

    vcx.simulate_keystrokes("secondary-z");
    settle(vcx);
    assert_eq!(visible(&view, vcx), 2, "grid should list the restored file");
    assert!(view.read_with(vcx, |this, _| this.process.as_ref().is_some()));
}

fn visible(view: &gpui::Entity<crate::SortieWindow>, vcx: &mut gpui::VisualTestContext) -> usize {
    view.read_with(vcx, |this, cx| this.list().read(cx).visible_count())
}

fn open_panel_with_target<'a>(
    cx: &'a mut TestAppContext,
    fx: &Fixture,
) -> &'a mut gpui::VisualTestContext {
    fs::create_dir_all(&fx.out).expect("out dir");
    let (_view, vcx) = open_window(cx, fx);
    vcx.simulate_keystrokes("secondary-a");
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
    vcx
}

#[gpui::test]
fn run_button_copies_files(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let vcx = open_panel_with_target(cx, &fx);
    let run = vcx.debug_bounds("process-run").expect("run button");
    vcx.simulate_click(run.center(), Modifiers::none());
    settle(vcx);
    assert_eq!(jpgs_under(&fx.out), 2);
    assert!(vcx.debug_bounds("process-undo").is_some());
}

#[gpui::test]
fn second_run_of_a_finished_plan_is_ignored(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let vcx = open_panel_with_target(cx, &fx);
    vcx.simulate_keystrokes("secondary-enter");
    settle(vcx);
    let after_first = files_under(&fx.out);
    vcx.simulate_keystrokes("secondary-enter");
    settle(vcx);
    assert_eq!(files_under(&fx.out), after_first);
    vcx.simulate_keystrokes("secondary-z");
    settle(vcx);
    assert_eq!(jpgs_under(&fx.out), 0, "one undo reverts the only run");
}

#[gpui::test]
fn cancel_button_ends_the_run_and_undo_restores(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let vcx = open_panel_with_target(cx, &fx);
    vcx.simulate_keystrokes("secondary-enter");
    let cancel = vcx
        .debug_bounds("process-cancel")
        .expect("cancel button shows while running");
    vcx.simulate_click(cancel.center(), Modifiers::none());
    settle(vcx);
    assert!(
        vcx.debug_bounds("process-cancel").is_none(),
        "cancel button goes away once the run ends"
    );
    assert_eq!(jpgs_under(&fx.photos), 2, "originals must stay in place");
    let undo = vcx
        .debug_bounds("process-undo")
        .expect("a finished or cancelled run can be undone");
    vcx.simulate_click(undo.center(), Modifiers::none());
    settle(vcx);
    assert_eq!(jpgs_under(&fx.out), 0, "undo removes whatever was copied");
    assert_eq!(jpgs_under(&fx.photos), 2, "originals must stay in place");
}

#[gpui::test]
fn finished_report_keeps_the_run_strategy(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    fs::create_dir_all(&fx.out).expect("out dir");
    let (view, vcx) = open_window(cx, &fx);

    vcx.simulate_keystrokes("secondary-a");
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

    vcx.simulate_keystrokes("secondary-enter");
    settle(vcx);
    let head = |vcx: &mut gpui::VisualTestContext| {
        view.read_with(vcx, |this, cx| {
            this.process
                .as_ref()
                .and_then(|p| p.read(cx).finished_head(crate::i18n::Language::En))
        })
    };
    assert_eq!(head(vcx).as_deref(), Some("copied"));

    let mv = vcx
        .debug_bounds("process-strategy-move")
        .expect("move strategy button is laid out");
    vcx.simulate_click(mv.center(), Modifiers::none());
    settle(vcx);
    assert_eq!(head(vcx).as_deref(), Some("copied"));
}

fn reject_item(path: std::path::PathBuf) -> sortie_core::plan::PlanItem {
    sortie_core::plan::PlanItem {
        path,
        date: None,
        tags: sortie_core::TagSet::default(),
        rating: sortie_core::Rating::default(),
        label: sortie_core::Label::None,
    }
}

#[gpui::test]
fn run_button_counts_only_rejects_the_plan_will_move(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["live.jpg", "gone-later.jpg"]);
    let rejected_dir = fx.photos.join("_rejected");
    fs::create_dir_all(&rejected_dir).expect("rejected dir");
    fs::write(rejected_dir.join("already.jpg"), b"x").expect("write already rejected");
    let rejects = vec![
        reject_item(fx.photos.join("live.jpg")),
        reject_item(rejected_dir.join("already.jpg")),
        reject_item(fx.photos.join("vanished.jpg")),
    ];
    let root = fx.photos.clone();
    let (panel, vcx) = cx.add_window_view(|_window, cx| {
        crate::process_panel::ProcessPanel::new(root, Vec::new(), rejects, None, cx)
    });
    settle(vcx);
    assert_eq!(
        panel.read_with(vcx, |p, _| p.run_label(crate::i18n::Language::En)),
        "Move 1 file"
    );
}

#[gpui::test]
fn broken_sidecar_is_listed_apart_from_skipped_files(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    fs::write(fx.photos.join("a.xmp"), b"<broken").expect("write broken sidecar");
    fs::create_dir_all(&fx.out).expect("out dir");
    let (_view, vcx) = open_window(cx, &fx);

    vcx.simulate_keystrokes("3");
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

    assert!(
        vcx.debug_bounds("process-sidecar-problems").is_some(),
        "the broken sidecar should get its own section"
    );
    assert!(
        vcx.debug_bounds("process-skipped").is_none(),
        "the media file is not skipped"
    );
}
