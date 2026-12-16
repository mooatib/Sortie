use std::path::Path;

#[cfg(test)]
use std::{fs, path::PathBuf};

use gpui::{App, Global};
use sortie_core::{OsTrash, Trash, TrashError};

#[derive(Clone)]
pub(crate) enum TrashChoice {
    #[cfg_attr(test, allow(dead_code))]
    Os,
    #[cfg(test)]
    Folder(PathBuf),
}

impl Global for TrashChoice {}

impl TrashChoice {
    #[cfg(not(test))]
    pub(crate) fn current(cx: &App) -> Self {
        cx.try_global::<Self>().cloned().unwrap_or(Self::Os)
    }

    #[cfg(test)]
    pub(crate) fn current(cx: &App) -> Self {
        cx.try_global::<Self>().cloned().unwrap_or_else(|| {
            panic!("tests must set TrashChoice::Folder before using the process panel")
        })
    }
}

impl Trash for TrashChoice {
    fn trash(&self, path: &Path) -> Result<(), TrashError> {
        match self {
            Self::Os => OsTrash.trash(path),
            #[cfg(test)]
            Self::Folder(bin) => move_to_folder(path, bin),
        }
    }
}

#[cfg(test)]
fn move_to_folder(path: &Path, bin: &Path) -> Result<(), TrashError> {
    fs::create_dir_all(bin).map_err(|err| TrashError(err.to_string()))?;
    let target = (0..)
        .map(|index| bin.join(index.to_string()))
        .find(|candidate| !candidate.exists())
        .ok_or_else(|| TrashError("no free trash slot".to_string()))?;
    fs::hard_link(path, &target).map_err(|err| TrashError(err.to_string()))?;
    fs::remove_file(path).map_err(|err| TrashError(err.to_string()))
}
