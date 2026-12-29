use std::fs;

use gpui::{Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, px, size};

use super::{Fixture, open_window, settle};
use crate::SortieWindow;
use crate::i18n::Language;

fn bounds(vcx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    vcx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is laid out"))
}

fn click(vcx: &mut VisualTestContext, selector: &'static str) {
    let position = bounds(vcx, selector).center();
    vcx.simulate_click(position, Modifiers::none());
    settle(vcx);
}

fn choose_target(vcx: &mut VisualTestContext, fx: &Fixture) {
    fs::create_dir_all(&fx.out).expect("out dir");
    click(vcx, "process-choose-target");
    let out = fx.out.clone();
    vcx.simulate_path_prompt_response(move |_| Some(vec![out]));
    settle(vcx);
}

fn label(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext, language: Language) -> String {
    view.read_with(vcx, |this, cx| {
        this.process
            .as_ref()
            .expect("panel is open")
            .read(cx)
            .run_label(language)
    })
}

#[gpui::test]
fn settings_sit_left_of_the_plan_and_the_action_stays_on_screen(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..80).map(|ix| format!("{ix:02}.jpg")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let fx = Fixture::new(&names);
    let (_view, vcx) = open_window(cx, &fx);
    vcx.simulate_resize(size(px(900.), px(480.)));
    vcx.simulate_keystrokes("secondary-a p secondary-e");
    settle(vcx);
    choose_target(vcx, &fx);

    let settings = bounds(vcx, "process-settings");
    let plan = bounds(vcx, "process-plan");
    let run = bounds(vcx, "process-run");
    assert!(settings.right() <= plan.left());
    assert_eq!(settings.top(), plan.top());
    assert!(plan.right() <= px(900.));
    assert!(plan.bottom() <= run.top());
    assert!(run.bottom() <= px(480.));
    assert!(run.right() <= px(900.));
}

#[gpui::test]
fn run_button_names_what_it_will_do(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg", "c.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    vcx.simulate_keystrokes("x p p secondary-e");
    settle(vcx);
    assert_eq!(label(&view, vcx, Language::En), "Copy");

    choose_target(vcx, &fx);
    assert_eq!(label(&view, vcx, Language::En), "Copy 2, move 1");

    click(vcx, "process-move-rejected");
    assert_eq!(label(&view, vcx, Language::En), "Copy 2 files");
    assert_eq!(label(&view, vcx, Language::Fr), "Copier 2 fichiers");

    click(vcx, "process-move-rejected");
    click(vcx, "process-strategy-move");
    assert_eq!(label(&view, vcx, Language::En), "Move 3 files");
}

#[gpui::test]
fn the_summary_leaves_out_empty_counts(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    vcx.simulate_keystrokes("x p secondary-e");
    settle(vcx);
    choose_target(vcx, &fx);
    click(vcx, "process-preset-4");
    let summary = view.read_with(vcx, |this, cx| {
        this.process
            .as_ref()
            .expect("panel is open")
            .read(cx)
            .summary(Language::En)
    });
    assert_eq!(summary, "1 to copy, 1 to move, 1 new folder");
}

#[gpui::test]
fn settings_do_not_change_while_a_run_is_in_progress(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    vcx.simulate_keystrokes("secondary-a p secondary-e");
    settle(vcx);
    choose_target(vcx, &fx);
    let in_place = bounds(vcx, "process-strategy-in-place").center();
    vcx.simulate_keystrokes("secondary-enter");
    vcx.simulate_click(in_place, Modifiers::none());
    assert_eq!(label(&view, vcx, Language::En), "Copy 2 files");
    settle(vcx);
    assert_eq!(label(&view, vcx, Language::En), "Copy 2 files");
}

fn needs_target(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> bool {
    view.read_with(vcx, |this, cx| {
        this.process
            .as_ref()
            .expect("panel is open")
            .read(cx)
            .needs_target()
    })
}

#[gpui::test]
fn a_target_is_asked_for_only_when_the_plan_needs_one(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let (view, vcx) = open_window(cx, &fx);
    vcx.simulate_keystrokes("x secondary-e");
    settle(vcx);
    assert_eq!(label(&view, vcx, Language::En), "Move 1 file");
    assert!(!needs_target(&view, vcx));

    vcx.simulate_keystrokes("escape");
    settle(vcx);
    vcx.simulate_keystrokes("p secondary-e");
    settle(vcx);
    assert!(needs_target(&view, vcx));
    choose_target(vcx, &fx);
    assert!(!needs_target(&view, vcx));
}

#[gpui::test]
fn a_long_problem_leaves_room_for_the_file_name(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    fs::write(fx.photos.join("a.xmp"), b"<broken").expect("write broken sidecar");
    let (_view, vcx) = open_window(cx, &fx);
    vcx.simulate_keystrokes("3 secondary-e");
    settle(vcx);
    choose_target(vcx, &fx);
    vcx.simulate_resize(size(px(500.), px(700.)));
    settle(vcx);
    let list = bounds(vcx, "process-sidecar-problems");
    let reason = bounds(vcx, "process-sidecar-problem-reason-0");
    assert!(reason.right() <= list.right());
    assert!(reason.left() > list.left() + px(50.));
}
