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
            this.process()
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
