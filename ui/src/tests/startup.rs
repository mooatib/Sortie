use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{Entity, TestAppContext, VisualTestContext};

use super::{Fixture, FolderTrash, settle};
use crate::i18n::Language;
use crate::trash::install_trash;
use crate::{SortieWindow, bind_keys};

fn launch<'a>(
    cx: &'a mut TestAppContext,
    fx: &Fixture,
    db: PathBuf,
    folders: &[PathBuf],
) -> (Entity<SortieWindow>, &'a mut VisualTestContext) {
    let bin = fx.bin.clone();
    cx.update(|app| {
        app.set_global(Language::En);
        install_trash(app, Arc::new(FolderTrash { bin }));
        bind_keys(app);
    });
    let thumbs = fx.thumbs.clone();
    let folders = folders.to_vec();
    let (view, vcx) = cx.add_window_view(|window, cx| {
        let mut view = SortieWindow::new(window, cx, Some(db), Some(thumbs));
        for folder in folders {
            view.open_path(folder, cx);
        }
        view
    });
    settle(vcx);
    (view, vcx)
}

fn row_count(view: &Entity<SortieWindow>, vcx: &mut VisualTestContext) -> usize {
    view.read_with(vcx, |this, cx| this.list().read(cx).session().rows().len())
}

#[gpui::test]
fn a_folder_given_at_first_launch_is_listed_once_the_database_is_ready(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg", "b.jpg"]);
    let db = fx.db.with_file_name("profile").join("sortie.db");
    let (view, vcx) = launch(cx, &fx, db.clone(), std::slice::from_ref(&fx.photos));
    assert!(db.exists());
    assert_eq!(row_count(&view, vcx), 2);
    view.read_with(vcx, |this, _| {
        assert!(!this.scanning());
        assert_eq!(this.notice(), None);
    });
}

#[gpui::test]
fn the_last_folder_asked_for_during_startup_wins(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let other = fx.photos.with_file_name("other");
    fs::create_dir_all(&other).expect("other dir");
    for name in ["b.jpg", "c.jpg"] {
        fs::write(other.join(name), b"not really a jpeg").expect("write photo");
    }
    let (view, vcx) = launch(cx, &fx, fx.db.clone(), &[fx.photos.clone(), other.clone()]);
    assert_eq!(row_count(&view, vcx), 2);
    view.read_with(vcx, |this, _| assert_eq!(this.folder(), Some(&other)));
}

#[gpui::test]
fn a_database_that_cannot_be_opened_still_lists_the_folder(cx: &mut TestAppContext) {
    let fx = Fixture::new(&["a.jpg"]);
    let db = fx.db.clone();
    fs::create_dir_all(&db).expect("folder in the way of the database");
    let (view, vcx) = launch(cx, &fx, db, std::slice::from_ref(&fx.photos));
    assert_eq!(row_count(&view, vcx), 1);
    view.read_with(vcx, |this, _| {
        assert!(!this.scanning());
        assert!(this.notice().is_some());
    });
}
