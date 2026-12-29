use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::PlannedOp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Source,
    Target,
    Outside,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestinationGroup {
    pub anchor: Anchor,
    pub folder: PathBuf,
    pub operations: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewRow {
    Group(usize),
    Operation { group: usize, index: usize },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanPreview {
    pub groups: Vec<DestinationGroup>,
    pub rows: Vec<PreviewRow>,
}

impl PlanPreview {
    pub fn new(operations: &[PlannedOp], source: &Path, target: Option<&Path>) -> Self {
        let mut folders: BTreeMap<&Path, Vec<usize>> = BTreeMap::new();
        for (index, op) in operations.iter().enumerate() {
            let folder = op.destination.parent().unwrap_or(&op.destination);
            folders.entry(folder).or_default().push(index);
        }
        let mut preview = Self::default();
        for (folder, indices) in folders {
            let (anchor, shown) = anchor_folder(folder, source, target);
            let group = preview.groups.len();
            preview.rows.push(PreviewRow::Group(group));
            preview.rows.extend(
                indices
                    .iter()
                    .map(|&index| PreviewRow::Operation { group, index }),
            );
            preview.groups.push(DestinationGroup {
                anchor,
                folder: shown.to_path_buf(),
                operations: indices,
            });
        }
        preview
    }
}

pub fn path_within<'a>(path: &'a Path, root: &Path) -> &'a Path {
    match path.strip_prefix(root) {
        Ok(rest) if !rest.as_os_str().is_empty() => rest,
        _ => path,
    }
}

fn anchor_folder<'a>(folder: &'a Path, source: &Path, target: Option<&Path>) -> (Anchor, &'a Path) {
    let under = |anchor: Anchor, root: &Path| {
        let rest = folder.strip_prefix(root).ok()?;
        Some((root.components().count(), anchor, rest))
    };
    let in_source = under(Anchor::Source, source);
    let in_target = target.and_then(|root| under(Anchor::Target, root));
    let deepest = match (in_source, in_target) {
        (Some(source), Some(target)) if target.0 > source.0 => Some(target),
        (source, target) => source.or(target),
    };
    match deepest {
        Some((_, anchor, rest)) => (anchor, rest),
        None => (Anchor::Outside, folder),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::OpKind;

    fn op(source: &str, destination: &str) -> PlannedOp {
        PlannedOp {
            kind: OpKind::Copy,
            source: source.into(),
            destination: destination.into(),
            collision_suffixed: false,
        }
    }

    fn headings(preview: &PlanPreview) -> Vec<(Anchor, &Path, usize)> {
        preview
            .groups
            .iter()
            .map(|group| (group.anchor, group.folder.as_path(), group.operations.len()))
            .collect()
    }

    #[test]
    fn groups_by_destination_folder_and_keeps_plan_order_inside() {
        let ops = [
            op("/in/b.jpg", "/out/2024/b.jpg"),
            op("/in/x.jpg", "/in/_rejected/x.jpg"),
            op("/in/c.jpg", "/out/2023/c.jpg"),
            op("/in/a.jpg", "/out/2024/a.jpg"),
        ];
        let preview = PlanPreview::new(&ops, Path::new("/in"), Some(Path::new("/out")));
        assert_eq!(
            headings(&preview),
            [
                (Anchor::Source, Path::new("_rejected"), 1),
                (Anchor::Target, Path::new("2023"), 1),
                (Anchor::Target, Path::new("2024"), 2),
            ]
        );
        assert_eq!(
            preview.rows,
            [
                PreviewRow::Group(0),
                PreviewRow::Operation { group: 0, index: 1 },
                PreviewRow::Group(1),
                PreviewRow::Operation { group: 1, index: 2 },
                PreviewRow::Group(2),
                PreviewRow::Operation { group: 2, index: 0 },
                PreviewRow::Operation { group: 2, index: 3 },
            ]
        );
    }

    #[test]
    fn the_root_itself_has_an_empty_folder() {
        let ops = [op("/in/a.jpg", "/out/a.jpg")];
        let preview = PlanPreview::new(&ops, Path::new("/in"), Some(Path::new("/out/")));
        assert_eq!(headings(&preview), [(Anchor::Target, Path::new(""), 1)]);
    }

    #[test]
    fn the_deepest_root_wins_when_roots_are_nested() {
        let ops = [op("/in/a.jpg", "/in/sorted/2024/a.jpg")];
        let preview = PlanPreview::new(&ops, Path::new("/in"), Some(Path::new("/in/sorted")));
        assert_eq!(headings(&preview), [(Anchor::Target, Path::new("2024"), 1)]);

        let ops = [op("/all/in/a.jpg", "/all/in/_rejected/a.jpg")];
        let preview = PlanPreview::new(&ops, Path::new("/all/in"), Some(Path::new("/all")));
        assert_eq!(
            headings(&preview),
            [(Anchor::Source, Path::new("_rejected"), 1)]
        );
    }

    #[test]
    fn folders_outside_both_roots_stay_whole() {
        let ops = [op("/in/a.jpg", "/input/a.jpg")];
        let preview = PlanPreview::new(&ops, Path::new("/in"), None);
        assert_eq!(
            headings(&preview),
            [(Anchor::Outside, Path::new("/input"), 1)]
        );
    }

    #[test]
    fn path_within_shortens_only_paths_under_the_root() {
        let root = Path::new("/in");
        assert_eq!(
            path_within(Path::new("/in/sub/a.jpg"), root),
            Path::new("sub/a.jpg")
        );
        assert_eq!(
            path_within(Path::new("/input/a.jpg"), root),
            Path::new("/input/a.jpg")
        );
        assert_eq!(path_within(root, root), root);
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_names_are_grouped_and_shortened() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let folder = Path::new("/out").join(OsStr::from_bytes(b"caf\xe9"));
        let source = Path::new("/in").join(OsStr::from_bytes(b"\xff.jpg"));
        let ops = [PlannedOp {
            kind: OpKind::Move,
            source: source.clone(),
            destination: folder.join("a.jpg"),
            collision_suffixed: false,
        }];
        let preview = PlanPreview::new(&ops, Path::new("/in"), Some(Path::new("/out")));
        assert_eq!(
            preview.groups[0].folder.as_os_str(),
            OsStr::from_bytes(b"caf\xe9")
        );
        assert_eq!(
            path_within(&source, Path::new("/in")).as_os_str(),
            OsStr::from_bytes(b"\xff.jpg")
        );
    }
}
