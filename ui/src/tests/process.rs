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
fn header_counts_only_rejects_the_plan_will_move(cx: &mut TestAppContext) {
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
    assert_eq!(panel.read_with(vcx, |p, _| p.rejected_count()), 1);
}
