use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct TrashError(pub String);

pub trait Trash {
    fn trash(&self, path: &Path) -> Result<(), TrashError>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct OsTrash;

impl Trash for OsTrash {
    fn trash(&self, path: &Path) -> Result<(), TrashError> {
        ::trash::delete(path).map_err(|err| TrashError(err.to_string()))
    }
}
