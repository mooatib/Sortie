use std::path::Path;
use std::sync::Arc;

use gpui::{App, Global};
use sortie_core::{OsTrash, Trash, TrashError};

#[derive(Clone)]
pub(crate) struct TrashHandle(Arc<dyn Trash + Send + Sync>);

impl Global for TrashHandle {}

impl TrashHandle {
    pub(crate) fn current(cx: &App) -> Option<Self> {
        cx.try_global::<Self>().cloned()
    }
}

impl Trash for TrashHandle {
    fn trash(&self, path: &Path) -> Result<(), TrashError> {
        self.0.trash(path)
    }
}

pub fn install_os_trash(cx: &mut App) {
    install_trash(cx, Arc::new(OsTrash));
}

pub(crate) fn install_trash(cx: &mut App, trash: Arc<dyn Trash + Send + Sync>) {
    cx.set_global(TrashHandle(trash));
}
