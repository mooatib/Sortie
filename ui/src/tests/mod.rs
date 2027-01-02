use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use sortie_core::{Trash, TrashError};
use tempfile::TempDir;

use crate::i18n::Language;
use crate::trash::install_trash;
use crate::{SortieWindow, bind_keys};

mod decisions;
mod filter_scroll;
mod folder_menu;
mod grid;
mod grid_header;
mod layout;
mod overlays;
mod process;
mod process_layout;
mod process_preview;
mod ratings;
mod redesign;
mod right_panel;
mod selection;
mod settings;
mod settings_screen;
mod shortcuts;
mod sorting;
mod startup;

pub(crate) struct Fixture {
    _dir: TempDir,
    photos: PathBuf,
    db: PathBuf,
    thumbs: PathBuf,
    out: PathBuf,
    bin: PathBuf,
}

impl Fixture {
    fn new(files: &[&str]) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let photos = dir.path().join("photos");
        fs::create_dir_all(&photos).expect("photos dir");
        for name in files {
            fs::write(photos.join(name), b"not really a jpeg").expect("write photo");
        }
        Self {
            photos,
            db: dir.path().join("sortie.db"),
            thumbs: dir.path().join("thumbs"),
            out: dir.path().join("out"),
            bin: dir.path().join("bin"),
            _dir: dir,
        }
    }
}

struct FolderTrash {
    bin: PathBuf,
}

impl Trash for FolderTrash {
    fn trash(&self, path: &Path) -> Result<(), TrashError> {
        fs::create_dir_all(&self.bin).map_err(|err| TrashError(err.to_string()))?;
        let target = (0..)
            .map(|index| self.bin.join(index.to_string()))
            .find(|candidate| !candidate.exists())
            .ok_or_else(|| TrashError("no free trash slot".to_string()))?;
        fs::hard_link(path, &target).map_err(|err| TrashError(err.to_string()))?;
        fs::remove_file(path).map_err(|err| TrashError(err.to_string()))
    }
}

pub(crate) fn settle(vcx: &mut VisualTestContext) {
    for _ in 0..30 {
        vcx.executor().advance_clock(Duration::from_millis(100));
        vcx.run_until_parked();
    }
}

pub(crate) fn open_window<'a>(
    cx: &'a mut TestAppContext,
    fx: &Fixture,
) -> (Entity<SortieWindow>, &'a mut VisualTestContext) {
    let bin = fx.bin.clone();
    cx.update(|app| {
        app.set_global(Language::En);
        install_trash(app, Arc::new(FolderTrash { bin }));
        bind_keys(app);
    });
    let db = fx.db.clone();
    let thumbs = fx.thumbs.clone();
    let folder = fx.photos.clone();
    let (view, vcx) =
        cx.add_window_view(|window, cx| SortieWindow::new(window, cx, Some(db), Some(thumbs)));
    view.update(vcx, |this, cx| this.open_path(folder, cx));
    vcx.run_until_parked();
    (view, vcx)
}
