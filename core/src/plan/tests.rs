use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::*;
use crate::file_entry::{FileEntry, FileKind};
use crate::session::FileState;
use crate::tags::{Label, Rating};

fn write(path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, b"x").unwrap();
}

fn item(path: &Path, date: Option<CivilDate>, tags: &[&str]) -> PlanItem {
    PlanItem {
        path: path.to_path_buf(),
        date,
        tags: TagSet::from_names(tags.iter().map(|t| t.to_string())),
        rating: Rating::default(),
        label: Label::None,
    }
}

fn rated(mut item: PlanItem, stars: u8, label: Label) -> PlanItem {
    item.rating = Rating::new(stars).unwrap();
    item.label = label;
    item
}

fn with_sidecars(mut settings: OutputSettings) -> OutputSettings {
    settings.write_sidecars = true;
    settings
}

fn day() -> Option<CivilDate> {
    CivilDate::new(2024, 3, 9)
}

fn settings(strategy: Strategy, target: Option<&Path>, pattern: &str) -> OutputSettings {
    OutputSettings {
        strategy,
        target: target.map(Path::to_path_buf),
        pattern: FolderPattern::parse(pattern).unwrap(),
        move_rejected: true,
        write_sidecars: false,
    }
}

fn setup(names: &[&str]) -> (TempDir, PathBuf, PathBuf) {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("src");
    let dst = tmp.path().join("dst");
    fs::create_dir_all(&dst).unwrap();
    for name in names {
        write(&src.join(name));
    }
    (tmp, src, dst)
}

#[test]
fn copy_plans_into_pattern_folders() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    let items = [item(&src.join("a.jpg"), day(), &["Paris"])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::Copy, Some(&dst), "{year}/{month}-{day} {tag}"),
    )
    .unwrap();
    assert_eq!(plan.operations.len(), 1);
    let op = &plan.operations[0];
    assert_eq!(op.kind, OpKind::Copy);
    assert_eq!(op.source, src.join("a.jpg"));
    assert_eq!(
        op.destination,
        dst.join("2024").join("03-09 Paris").join("a.jpg")
    );
    assert!(!op.collision_suffixed);
    assert_eq!(
        plan.dirs_to_create,
        vec![dst.join("2024"), dst.join("2024").join("03-09 Paris")]
    );
    assert_eq!(
        (plan.copy_count(), plan.move_count(), plan.collision_count()),
        (1, 0, 0)
    );
}

#[test]
fn planning_writes_nothing() {
    let (t, src, dst) = setup(&["a.jpg"]);
    let items = [item(&src.join("a.jpg"), day(), &[])];
    build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::Move, Some(&dst), "{year}"),
    )
    .unwrap();
    assert!(!dst.join("2024").exists());
    assert!(src.join("a.jpg").exists());
    assert_eq!(fs::read_dir(&dst).unwrap().count(), 0);
    drop(t);
}

#[test]
fn move_plans_moves() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(&items, &[], &src, &settings(Strategy::Move, Some(&dst), "")).unwrap();
    assert_eq!(plan.operations[0].kind, OpKind::Move);
    assert_eq!(plan.operations[0].destination, dst.join("a.jpg"));
    assert!(plan.dirs_to_create.is_empty());
    assert_eq!(plan.move_count(), 1);
}

#[test]
fn copy_and_move_need_a_target() {
    let (_t, src, _dst) = setup(&["a.jpg"]);
    let items = [item(&src.join("a.jpg"), day(), &[])];
    for strategy in [Strategy::Copy, Strategy::Move] {
        assert_eq!(
            build_plan(&items, &[], &src, &settings(strategy, None, "{year}")),
            Err(PlanError::NoTarget)
        );
    }
}

#[test]
fn default_strategy_is_copy() {
    assert_eq!(Strategy::default(), Strategy::Copy);
    assert_eq!(OutputSettings::default().strategy, Strategy::Copy);
}

#[test]
fn organize_in_place_moves_inside_the_root_and_ignores_target() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    let items = [item(&src.join("a.jpg"), day(), &["x"])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::OrganizeInPlace, Some(&dst), "{year}"),
    )
    .unwrap();
    let op = &plan.operations[0];
    assert_eq!(op.kind, OpKind::Move);
    assert_eq!(op.destination, src.join("2024").join("a.jpg"));
}

#[test]
fn organize_in_place_works_without_a_target() {
    let (_t, src, _dst) = setup(&["a.jpg"]);
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::OrganizeInPlace, None, "{year}"),
    )
    .unwrap();
    assert_eq!(plan.operations.len(), 1);
}

#[test]
fn file_already_in_place_is_skipped() {
    let (_t, src, _dst) = setup(&[]);
    write(&src.join("2024").join("a.jpg"));
    let items = [item(&src.join("2024").join("a.jpg"), day(), &[])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::OrganizeInPlace, None, "{year}"),
    )
    .unwrap();
    assert!(plan.operations.is_empty());
    assert_eq!(plan.skipped.len(), 1);
    assert_eq!(plan.skipped[0].reason, SkipReason::AlreadyAtDestination);
}

#[test]
fn copy_onto_itself_is_skipped_not_suffixed() {
    let (_t, src, _dst) = setup(&["a.jpg"]);
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(&items, &[], &src, &settings(Strategy::Copy, Some(&src), "")).unwrap();
    assert!(plan.operations.is_empty());
    assert_eq!(plan.skipped[0].reason, SkipReason::AlreadyAtDestination);
}

#[test]
fn vanished_source_is_skipped() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    let items = [
        item(&src.join("gone.jpg"), day(), &[]),
        item(&src.join("a.jpg"), day(), &[]),
    ];
    let plan = build_plan(&items, &[], &src, &settings(Strategy::Copy, Some(&dst), "")).unwrap();
    assert_eq!(plan.operations.len(), 1);
    assert_eq!(plan.skipped[0].source, src.join("gone.jpg"));
    assert_eq!(plan.skipped[0].reason, SkipReason::SourceVanished);
}

#[test]
fn collision_with_existing_file_gets_a_suffix() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    write(&dst.join("a.jpg"));
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(&items, &[], &src, &settings(Strategy::Copy, Some(&dst), "")).unwrap();
    assert_eq!(plan.operations[0].destination, dst.join("a (2).jpg"));
    assert!(plan.operations[0].collision_suffixed);
    assert_eq!(plan.collision_count(), 1);
}

#[test]
fn suffix_skips_numbers_that_are_taken() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    write(&dst.join("a.jpg"));
    write(&dst.join("a (2).jpg"));
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(&items, &[], &src, &settings(Strategy::Copy, Some(&dst), "")).unwrap();
    assert_eq!(plan.operations[0].destination, dst.join("a (3).jpg"));
}

#[test]
fn collisions_inside_the_plan_are_resolved_in_input_order() {
    let (_t, src, dst) = setup(&[]);
    write(&src.join("one").join("a.jpg"));
    write(&src.join("two").join("a.jpg"));
    write(&src.join("three").join("a.jpg"));
    let items = [
        item(&src.join("one").join("a.jpg"), day(), &[]),
        item(&src.join("two").join("a.jpg"), day(), &[]),
        item(&src.join("three").join("a.jpg"), day(), &[]),
    ];
    let plan = build_plan(&items, &[], &src, &settings(Strategy::Copy, Some(&dst), "")).unwrap();
    let names: Vec<_> = plan
        .operations
        .iter()
        .map(|op| op.destination.clone())
        .collect();
    assert_eq!(
        names,
        vec![
            dst.join("a.jpg"),
            dst.join("a (2).jpg"),
            dst.join("a (3).jpg")
        ]
    );
    assert_eq!(plan.collision_count(), 2);
}

#[test]
fn collisions_ignore_case() {
    let (_t, src, dst) = setup(&[]);
    write(&src.join("one").join("A.JPG"));
    write(&src.join("two").join("a.jpg"));
    let items = [
        item(&src.join("one").join("A.JPG"), day(), &[]),
        item(&src.join("two").join("a.jpg"), day(), &[]),
    ];
    let plan = build_plan(&items, &[], &src, &settings(Strategy::Copy, Some(&dst), "")).unwrap();
    assert_eq!(plan.operations[0].destination, dst.join("A.JPG"));
    assert_eq!(plan.operations[1].destination, dst.join("a (2).jpg"));
}

#[test]
fn names_without_extension_or_with_leading_dot_are_suffixed_sensibly() {
    let (_t, src, dst) = setup(&[]);
    write(&src.join("one").join("README"));
    write(&src.join("two").join("README"));
    write(&src.join("one").join(".hidden"));
    write(&src.join("two").join(".hidden"));
    let items = [
        item(&src.join("one").join("README"), day(), &[]),
        item(&src.join("two").join("README"), day(), &[]),
        item(&src.join("one").join(".hidden"), day(), &[]),
        item(&src.join("two").join(".hidden"), day(), &[]),
    ];
    let plan = build_plan(&items, &[], &src, &settings(Strategy::Copy, Some(&dst), "")).unwrap();
    assert_eq!(plan.operations[1].destination, dst.join("README (2)"));
    assert_eq!(plan.operations[3].destination, dst.join(".hidden (2)"));
}

#[test]
fn a_planned_file_never_overwrites_the_source_of_another_item() {
    let (_t, src, _dst) = setup(&[]);
    write(&src.join("2024").join("a.jpg"));
    write(&src.join("a.jpg"));
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::OrganizeInPlace, None, "{year}"),
    )
    .unwrap();
    assert_eq!(
        plan.operations[0].destination,
        src.join("2024").join("a (2).jpg")
    );
}

#[cfg(unix)]
#[test]
fn broken_symlink_at_the_destination_counts_as_taken() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    std::os::unix::fs::symlink(dst.join("nowhere"), dst.join("a.jpg")).unwrap();
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(&items, &[], &src, &settings(Strategy::Copy, Some(&dst), "")).unwrap();
    assert_eq!(plan.operations[0].destination, dst.join("a (2).jpg"));
}

#[cfg(unix)]
#[test]
fn symlink_to_a_folder_is_a_valid_destination_parent() {
    let (t, src, dst) = setup(&["a.jpg"]);
    let real = t.path().join("real");
    fs::create_dir_all(&real).unwrap();
    std::os::unix::fs::symlink(&real, dst.join("2024")).unwrap();
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::Copy, Some(&dst), "{year}"),
    )
    .unwrap();
    assert_eq!(plan.operations.len(), 1);
    assert!(plan.dirs_to_create.is_empty());
}

#[cfg(unix)]
#[test]
fn dangling_symlink_in_place_of_a_folder_skips_the_file() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    std::os::unix::fs::symlink(dst.join("nowhere"), dst.join("2024")).unwrap();
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::Copy, Some(&dst), "{year}"),
    )
    .unwrap();
    assert!(plan.operations.is_empty());
    assert_eq!(plan.skipped[0].reason, SkipReason::ParentIsFile);
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn non_utf8_names_survive_and_are_suffixed() {
    use std::ffi::OsString;
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    let (_t, src, dst) = setup(&[]);
    let name = OsString::from_vec(b"caf\xe9.jpg".to_vec());
    write(&src.join(&name));
    write(&dst.join(&name));
    let items = [item(&src.join(&name), day(), &[])];
    let plan = build_plan(&items, &[], &src, &settings(Strategy::Copy, Some(&dst), "")).unwrap();
    let dest = &plan.operations[0].destination;
    assert_eq!(dest.file_name().unwrap().as_bytes(), b"caf\xe9 (2).jpg");
}

#[test]
fn parent_that_is_a_file_skips_the_item() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    write(&dst.join("2024"));
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::Copy, Some(&dst), "{year}/{tag}"),
    )
    .unwrap();
    assert!(plan.operations.is_empty());
    assert_eq!(plan.skipped[0].reason, SkipReason::ParentIsFile);
}

#[test]
fn deeper_ancestor_that_is_a_file_skips_the_item() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    write(&dst.join("2024").join("untagged"));
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::Copy, Some(&dst), "{year}/{tag}/{day}"),
    )
    .unwrap();
    assert_eq!(plan.skipped[0].reason, SkipReason::ParentIsFile);
}

fn conflict_items(src: &Path) -> (PlanItem, PlanItem) {
    write(&src.join("untagged"));
    write(&src.join("b.jpg"));
    (
        item(&src.join("untagged"), day(), &["."]),
        item(&src.join("b.jpg"), day(), &[]),
    )
}

#[test]
fn a_planned_file_blocks_a_later_item_that_needs_that_folder() {
    let (_t, src, dst) = setup(&[]);
    let (file, needs_dir) = conflict_items(&src);
    let s = settings(Strategy::Copy, Some(&dst), "{tag}/{tag}");
    let plan = build_plan(&[file, needs_dir], &[], &src, &s).unwrap();
    assert_eq!(plan.operations.len(), 1);
    assert_eq!(plan.operations[0].destination, dst.join("untagged"));
    assert_eq!(plan.skipped[0].reason, SkipReason::ParentIsFile);
}

#[test]
fn a_planned_folder_blocks_a_later_file_with_that_name() {
    let (_t, src, dst) = setup(&[]);
    let (file, needs_dir) = conflict_items(&src);
    let s = settings(Strategy::Copy, Some(&dst), "{tag}/{tag}");
    let plan = build_plan(&[needs_dir, file], &[], &src, &s).unwrap();
    assert_eq!(plan.operations.len(), 2);
    assert_eq!(plan.operations[1].destination, dst.join("untagged (2)"));
    assert!(plan.operations[1].collision_suffixed);
}

#[test]
fn shared_folders_are_created_once() {
    let (_t, src, dst) = setup(&["a.jpg", "b.jpg"]);
    let items = [
        item(&src.join("a.jpg"), day(), &["x"]),
        item(&src.join("b.jpg"), day(), &["x"]),
    ];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::Copy, Some(&dst), "{year}/{tag}"),
    )
    .unwrap();
    assert_eq!(plan.dirs_to_create.len(), 2);
    assert_eq!(plan.operations.len(), 2);
}

#[test]
fn only_missing_folders_are_listed() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    fs::create_dir_all(dst.join("2024")).unwrap();
    let items = [item(&src.join("a.jpg"), day(), &["x"])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::Copy, Some(&dst), "{year}/{tag}"),
    )
    .unwrap();
    assert_eq!(plan.dirs_to_create, vec![dst.join("2024").join("x")]);
}

#[test]
fn missing_target_folder_is_planned_for_creation() {
    let (t, src, _dst) = setup(&["a.jpg"]);
    let target = t.path().join("new").join("target");
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::Copy, Some(&target), ""),
    )
    .unwrap();
    assert_eq!(
        plan.dirs_to_create,
        vec![t.path().join("new"), target.clone()]
    );
    assert_eq!(plan.operations[0].destination, target.join("a.jpg"));
}

#[test]
fn plan_is_deterministic() {
    let (_t, src, dst) = setup(&["a.jpg", "b.jpg", "c.jpg"]);
    write(&dst.join("b.jpg"));
    let items: Vec<_> = ["c.jpg", "a.jpg", "b.jpg"]
        .iter()
        .map(|n| item(&src.join(n), day(), &["t"]))
        .collect();
    let s = settings(Strategy::Copy, Some(&dst), "");
    assert_eq!(
        build_plan(&items, &[], &src, &s),
        build_plan(&items, &[], &src, &s)
    );
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    let order: Vec<_> = plan.operations.iter().map(|o| o.source.clone()).collect();
    assert_eq!(
        order,
        items.iter().map(|i| i.path.clone()).collect::<Vec<_>>()
    );
}

#[test]
fn path_without_a_file_name_is_skipped() {
    let (_t, _src, dst) = setup(&[]);
    let items = [item(Path::new("/"), day(), &[])];
    let plan = build_plan(&items, &[], &dst, &settings(Strategy::Copy, Some(&dst), "")).unwrap();
    assert_eq!(plan.skipped[0].reason, SkipReason::NoFileName);
}

#[test]
fn skipped_item_leaves_no_claims_behind() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    write(&dst.join("2024"));
    let items = [
        item(&src.join("gone.jpg"), day(), &[]),
        item(&src.join("a.jpg"), None, &[]),
    ];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::Copy, Some(&dst), "{year}"),
    )
    .unwrap();
    assert_eq!(
        plan.operations[0].destination,
        dst.join("unknown").join("a.jpg")
    );
}

fn row(path: &Path, decision: Decision, tag: &str) -> Row {
    let entry = FileEntry {
        path: path.to_path_buf(),
        size: 1,
        modified: None,
        created: None,
        kind: FileKind::Image,
    };
    let mut tags = TagSet::new();
    if !tag.is_empty() {
        tags.insert(tag).unwrap();
    }
    Row::new(
        entry,
        FileState {
            decision,
            tags,
            ..FileState::default()
        },
    )
}

#[test]
fn keep_items_takes_only_kept_rows_in_order() {
    let rows = [
        row(Path::new("/a"), Decision::Keep, "x"),
        row(Path::new("/b"), Decision::Reject, ""),
        row(Path::new("/c"), Decision::Undecided, ""),
        row(Path::new("/d"), Decision::Keep, ""),
    ];
    let items = keep_items(&rows, |_| day());
    let paths: Vec<_> = items.iter().map(|i| i.path.clone()).collect();
    assert_eq!(paths, vec![PathBuf::from("/a"), PathBuf::from("/d")]);
    assert_eq!(items[0].date, day());
    assert!(items[0].tags.contains("x"));
}

#[test]
fn items_at_follows_the_given_indices_and_skips_bad_ones() {
    let rows = [
        row(Path::new("/a"), Decision::Undecided, ""),
        row(Path::new("/b"), Decision::Undecided, ""),
    ];
    let items = items_at(&rows, &[1, 9, 0], |_| None);
    let paths: Vec<_> = items.iter().map(|i| i.path.clone()).collect();
    assert_eq!(paths, vec![PathBuf::from("/b"), PathBuf::from("/a")]);
}

#[test]
fn skip_reasons_have_readable_text() {
    assert_eq!(
        SkipReason::SourceVanished.to_string(),
        "the source file is gone"
    );
    assert!(
        SkipReason::Unreadable("denied".into())
            .to_string()
            .contains("denied")
    );
}

fn reject_settings(strategy: Strategy, target: Option<&Path>) -> OutputSettings {
    settings(strategy, target, "")
}

#[test]
fn reject_items_takes_only_rejected_rows_in_order() {
    let rows = [
        row(Path::new("/a"), Decision::Reject, ""),
        row(Path::new("/b"), Decision::Keep, ""),
        row(Path::new("/c"), Decision::Undecided, ""),
        row(Path::new("/d"), Decision::Reject, "x"),
    ];
    let items = reject_items(&rows, |_| day());
    let paths: Vec<_> = items.iter().map(|i| i.path.clone()).collect();
    assert_eq!(paths, vec![PathBuf::from("/a"), PathBuf::from("/d")]);
    assert_eq!(items[0].date, day());
}

#[test]
fn move_rejected_is_on_by_default() {
    assert!(OutputSettings::default().move_rejected);
}

#[test]
fn rejects_are_moved_into_the_rejected_folder_inside_the_source() {
    let (_t, src, dst) = setup(&["bad.jpg"]);
    let rejects = [item(&src.join("bad.jpg"), day(), &["Paris"])];
    let s = settings(Strategy::Copy, Some(&dst), "{year}/{tag}");
    let plan = build_plan(&[], &rejects, &src, &s).unwrap();
    assert_eq!(plan.operations.len(), 1);
    let op = &plan.operations[0];
    assert_eq!(op.kind, OpKind::Move);
    assert_eq!(op.destination, src.join("_rejected").join("bad.jpg"));
    assert_eq!(plan.dirs_to_create, vec![src.join("_rejected")]);
}

#[test]
fn rejects_alone_are_planned_without_a_target() {
    let (_t, src, _dst) = setup(&["bad.jpg"]);
    let rejects = [item(&src.join("bad.jpg"), day(), &[])];
    let s = reject_settings(Strategy::Copy, None);
    let plan = build_plan(&[], &rejects, &src, &s).unwrap();
    assert_eq!(plan.operations.len(), 1);
    assert_eq!(
        plan.operations[0].destination,
        src.join("_rejected").join("bad.jpg")
    );
}

#[test]
fn kept_items_still_need_a_target_even_with_rejects() {
    let (_t, src, _dst) = setup(&["a.jpg", "bad.jpg"]);
    let kept = [item(&src.join("a.jpg"), day(), &[])];
    let rejects = [item(&src.join("bad.jpg"), day(), &[])];
    let s = reject_settings(Strategy::Copy, None);
    assert_eq!(
        build_plan(&kept, &rejects, &src, &s),
        Err(PlanError::NoTarget)
    );
}

#[test]
fn a_reject_gets_a_suffix_when_a_kept_file_claims_the_name() {
    let (_t, src, _dst) = setup(&["a.jpg", "bad/a.jpg"]);
    let kept = [item(&src.join("a.jpg"), day(), &[])];
    let rejects = [item(&src.join("bad").join("a.jpg"), day(), &[])];
    let s = reject_settings(Strategy::OrganizeInPlace, None);
    let s = OutputSettings {
        pattern: FolderPattern::parse("_rejected").unwrap(),
        ..s
    };
    let plan = build_plan(&kept, &rejects, &src, &s).unwrap();
    assert_eq!(plan.operations.len(), 2);
    assert_eq!(
        plan.operations[0].destination,
        src.join("_rejected").join("a.jpg")
    );
    assert!(plan.operations[1].collision_suffixed);
    assert_ne!(
        plan.operations[0].destination,
        plan.operations[1].destination
    );
}

#[test]
fn two_rejects_with_the_same_name_do_not_collide() {
    let (_t, src, _dst) = setup(&["x/a.jpg", "y/a.jpg"]);
    let rejects = [
        item(&src.join("x").join("a.jpg"), day(), &[]),
        item(&src.join("y").join("a.jpg"), day(), &[]),
    ];
    let s = reject_settings(Strategy::OrganizeInPlace, None);
    let plan = build_plan(&[], &rejects, &src, &s).unwrap();
    assert_eq!(plan.operations.len(), 2);
    assert!(!plan.operations[0].collision_suffixed);
    assert!(plan.operations[1].collision_suffixed);
    assert_ne!(
        plan.operations[0].destination,
        plan.operations[1].destination
    );
    assert_eq!(plan.dirs_to_create, vec![src.join("_rejected")]);
}

#[test]
fn a_reject_already_in_the_rejected_folder_is_skipped() {
    let (_t, src, _dst) = setup(&["_rejected/a.jpg"]);
    let rejects = [item(&src.join("_rejected").join("a.jpg"), day(), &[])];
    let s = reject_settings(Strategy::OrganizeInPlace, None);
    let plan = build_plan(&[], &rejects, &src, &s).unwrap();
    assert!(plan.operations.is_empty());
    assert_eq!(plan.skipped.len(), 1);
    assert_eq!(plan.skipped[0].reason, SkipReason::AlreadyAtDestination);
}

#[test]
fn turning_move_rejected_off_plans_no_reject_operations() {
    let (_t, src, dst) = setup(&["bad.jpg"]);
    let rejects = [item(&src.join("bad.jpg"), day(), &[])];
    let s = OutputSettings {
        move_rejected: false,
        ..reject_settings(Strategy::Copy, Some(&dst))
    };
    let plan = build_plan(&[], &rejects, &src, &s).unwrap();
    assert!(plan.operations.is_empty());
    assert!(plan.skipped.is_empty());
    assert!(plan.dirs_to_create.is_empty());
}

#[test]
fn copy_strategy_with_rejects_gives_a_mixed_plan() {
    let (_t, src, dst) = setup(&["good.jpg", "bad.jpg"]);
    let kept = [item(&src.join("good.jpg"), day(), &[])];
    let rejects = [item(&src.join("bad.jpg"), day(), &[])];
    let s = reject_settings(Strategy::Copy, Some(&dst));
    let plan = build_plan(&kept, &rejects, &src, &s).unwrap();
    assert_eq!((plan.copy_count(), plan.move_count()), (1, 1));
    assert_eq!(plan.operations[0].kind, OpKind::Copy);
    assert_eq!(plan.operations[1].kind, OpKind::Move);
}

#[test]
fn a_vanished_reject_is_skipped() {
    let (_t, src, _dst) = setup(&[]);
    let rejects = [item(&src.join("gone.jpg"), day(), &[])];
    let s = reject_settings(Strategy::OrganizeInPlace, None);
    let plan = build_plan(&[], &rejects, &src, &s).unwrap();
    assert!(plan.operations.is_empty());
    assert_eq!(plan.skipped[0].reason, SkipReason::SourceVanished);
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn a_reject_with_a_non_utf8_name_is_planned() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let (_t, src, _dst) = setup(&[]);
    let odd = src.join(OsStr::from_bytes(b"caf\xe9.jpg"));
    write(&odd);
    let rejects = [item(&odd, day(), &[])];
    let s = reject_settings(Strategy::OrganizeInPlace, None);
    let plan = build_plan(&[], &rejects, &src, &s).unwrap();
    assert_eq!(plan.operations.len(), 1);
    assert_eq!(
        plan.operations[0].destination,
        src.join("_rejected").join(odd.file_name().unwrap())
    );
}

fn hash_of(bytes: &[u8]) -> crate::hash::QuickHash {
    *blake3::hash(bytes).as_bytes()
}

#[test]
fn write_sidecars_is_on_by_default() {
    assert!(OutputSettings::default().write_sidecars);
}

#[test]
fn copy_plans_a_new_sidecar_next_to_the_destination() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    let items = [rated(
        item(&src.join("a.jpg"), day(), &["Sky"]),
        4,
        Label::Red,
    )];
    let s = with_sidecars(settings(Strategy::Copy, Some(&dst), "{year}"));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert_eq!(plan.sidecars.len(), 1);
    let sidecar = &plan.sidecars[0];
    assert_eq!(sidecar.media, dst.join("2024").join("a.jpg"));
    assert_eq!(sidecar.path, dst.join("2024").join("a.xmp"));
    assert_eq!(sidecar.base, SidecarBase::New);
    let text = String::from_utf8(sidecar.content.clone()).unwrap();
    assert!(text.contains("<xmp:Rating>4</xmp:Rating>"));
    assert!(text.contains("<xmp:Label>Red</xmp:Label>"));
    assert!(text.contains("<rdf:li>Sky</rdf:li>"));
    assert_eq!((plan.sidecar_count(), plan.sidecar_merge_count()), (1, 0));
    assert!(!sidecar.path.exists());
}

#[test]
fn move_and_organize_in_place_plan_sidecars() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    let items = [rated(item(&src.join("a.jpg"), day(), &[]), 2, Label::None)];
    let moved = build_plan(
        &items,
        &[],
        &src,
        &with_sidecars(settings(Strategy::Move, Some(&dst), "")),
    )
    .unwrap();
    assert_eq!(moved.sidecars[0].path, dst.join("a.xmp"));
    let in_place = build_plan(
        &items,
        &[],
        &src,
        &with_sidecars(settings(Strategy::OrganizeInPlace, None, "{year}")),
    )
    .unwrap();
    assert_eq!(in_place.sidecars[0].path, src.join("2024").join("a.xmp"));
}

#[test]
fn nothing_to_write_means_no_sidecar() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let s = with_sidecars(settings(Strategy::Copy, Some(&dst), ""));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert!(plan.sidecars.is_empty());
}

#[test]
fn toggle_off_plans_no_sidecars() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    let items = [rated(
        item(&src.join("a.jpg"), day(), &["x"]),
        3,
        Label::Blue,
    )];
    let s = settings(Strategy::Copy, Some(&dst), "");
    assert!(!s.write_sidecars);
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert!(plan.sidecars.is_empty());
}

#[test]
fn already_at_destination_still_gets_a_sidecar() {
    let (_t, src, _dst) = setup(&["a.jpg"]);
    let items = [rated(item(&src.join("a.jpg"), day(), &[]), 5, Label::None)];
    let s = with_sidecars(settings(Strategy::OrganizeInPlace, None, ""));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert!(plan.operations.is_empty());
    assert_eq!(plan.skipped[0].reason, SkipReason::AlreadyAtDestination);
    assert_eq!(plan.sidecars.len(), 1);
    assert_eq!(plan.sidecars[0].media, src.join("a.jpg"));
    assert_eq!(plan.sidecars[0].path, src.join("a.xmp"));
}

#[test]
fn other_skips_get_no_sidecar() {
    let (_t, src, dst) = setup(&[]);
    let items = [rated(
        item(&src.join("gone.jpg"), day(), &[]),
        5,
        Label::None,
    )];
    let s = with_sidecars(settings(Strategy::Copy, Some(&dst), ""));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert_eq!(plan.skipped[0].reason, SkipReason::SourceVanished);
    assert!(plan.sidecars.is_empty());
}

#[test]
fn collision_suffixed_destination_names_the_sidecar_after_it() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    write(&dst.join("a.jpg"));
    let items = [rated(item(&src.join("a.jpg"), day(), &[]), 1, Label::None)];
    let s = with_sidecars(settings(Strategy::Copy, Some(&dst), ""));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert!(plan.operations[0].collision_suffixed);
    assert_eq!(plan.sidecars[0].path, dst.join("a (2).xmp"));
}

#[test]
fn sidecar_name_taken_by_a_planned_media_file_is_skipped_at_plan_time() {
    let (_t, src, dst) = setup(&["a.jpg", "a.xmp"]);
    let items = [
        rated(item(&src.join("a.jpg"), day(), &[]), 3, Label::None),
        item(&src.join("a.xmp"), day(), &[]),
    ];
    let s = with_sidecars(settings(Strategy::Copy, Some(&dst), ""));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert_eq!(plan.operations.len(), 2);
    assert!(plan.sidecars.is_empty());
    assert_eq!(plan.sidecar_problems.len(), 1);
    assert_eq!(plan.sidecar_problems[0].source, src.join("a.jpg"));
    assert_eq!(
        plan.sidecar_problems[0].reason,
        SkipReason::SidecarNameTaken
    );
}

#[test]
fn media_file_planned_before_its_clashing_sidecar_is_also_detected() {
    let (_t, src, dst) = setup(&["a.jpg", "a.xmp"]);
    let items = [
        item(&src.join("a.xmp"), day(), &[]),
        rated(item(&src.join("a.jpg"), day(), &[]), 3, Label::None),
    ];
    let s = with_sidecars(settings(Strategy::Copy, Some(&dst), ""));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert!(plan.sidecars.is_empty());
    assert_eq!(
        plan.sidecar_problems[0].reason,
        SkipReason::SidecarNameTaken
    );
}

#[test]
fn shared_base_name_gives_one_sidecar_and_one_problem() {
    let (_t, src, dst) = setup(&["a.jpg", "a.cr2"]);
    let items = [
        rated(item(&src.join("a.jpg"), day(), &[]), 3, Label::None),
        rated(item(&src.join("a.cr2"), day(), &[]), 3, Label::None),
    ];
    let s = with_sidecars(settings(Strategy::Copy, Some(&dst), ""));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert_eq!(plan.operations.len(), 2);
    assert_eq!(plan.sidecars.len(), 1);
    assert_eq!(plan.sidecars[0].media, dst.join("a.jpg"));
    assert!(plan.skipped.is_empty());
    assert_eq!(plan.sidecar_problems.len(), 1);
    assert_eq!(plan.sidecar_problems[0].source, src.join("a.cr2"));
    assert_eq!(plan.sidecar_problems[0].reason, SkipReason::SidecarShared);
}

#[test]
fn existing_sidecar_at_the_destination_is_merged_with_its_hash() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    let existing = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:crs=\"urn:c\" crs:Keep=\"1\"/></rdf:RDF></x:xmpmeta>";
    fs::write(dst.join("a.xmp"), existing).unwrap();
    let items = [rated(item(&src.join("a.jpg"), day(), &[]), 2, Label::None)];
    let s = with_sidecars(settings(Strategy::Copy, Some(&dst), ""));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert_eq!(
        plan.sidecars[0].base,
        SidecarBase::Merge {
            previous_hash: hash_of(existing)
        }
    );
    let text = String::from_utf8(plan.sidecars[0].content.clone()).unwrap();
    assert!(text.contains("crs:Keep=\"1\""));
    assert!(text.contains("<xmp:Rating>2</xmp:Rating>"));
    assert_eq!(plan.sidecar_merge_count(), 1);
    assert_eq!(fs::read(dst.join("a.xmp")).unwrap(), existing);
}

#[test]
fn sidecar_next_to_the_source_is_merged_but_left_alone() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    let existing = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmp:Label=\"Blue\"/></rdf:RDF></x:xmpmeta>";
    fs::write(src.join("a.xmp"), existing).unwrap();
    let items = [rated(item(&src.join("a.jpg"), day(), &[]), 2, Label::None)];
    let s = with_sidecars(settings(Strategy::Copy, Some(&dst), ""));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert_eq!(
        plan.sidecars[0].base,
        SidecarBase::FromSource {
            path: src.join("a.xmp"),
            hash: hash_of(existing)
        }
    );
    let text = String::from_utf8(plan.sidecars[0].content.clone()).unwrap();
    assert!(text.contains("<xmp:Label>Blue</xmp:Label>"));
    assert_eq!(fs::read(src.join("a.xmp")).unwrap(), existing);
    assert!(!dst.join("a.xmp").exists());
}

#[test]
fn malformed_existing_sidecar_becomes_a_sidecar_problem_and_the_media_still_moves() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    fs::write(dst.join("a.xmp"), b"<broken").unwrap();
    let items = [rated(item(&src.join("a.jpg"), day(), &[]), 2, Label::None)];
    let s = with_sidecars(settings(Strategy::Copy, Some(&dst), ""));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert_eq!(plan.operations.len(), 1);
    assert!(plan.sidecars.is_empty());
    assert!(plan.skipped.is_empty());
    assert_eq!(plan.sidecar_problems.len(), 1);
    assert_eq!(plan.sidecar_problems[0].source, src.join("a.jpg"));
    assert!(matches!(
        plan.sidecar_problems[0].reason,
        SkipReason::SidecarUnreadable(_)
    ));
}

#[cfg(unix)]
#[test]
fn a_linked_sidecar_is_not_touched() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    fs::write(dst.join("real.xmp"), b"<x/>").unwrap();
    std::os::unix::fs::symlink(dst.join("real.xmp"), dst.join("a.xmp")).unwrap();
    let items = [rated(item(&src.join("a.jpg"), day(), &[]), 2, Label::None)];
    let s = with_sidecars(settings(Strategy::Copy, Some(&dst), ""));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert!(plan.sidecars.is_empty());
    assert!(matches!(
        plan.sidecar_problems[0].reason,
        SkipReason::SidecarUnreadable(_)
    ));
}

#[test]
fn rejects_get_no_sidecar() {
    let (_t, src, _dst) = setup(&["bad.jpg"]);
    let rejects = [rated(
        item(&src.join("bad.jpg"), day(), &["x"]),
        1,
        Label::Red,
    )];
    let s = with_sidecars(reject_settings(Strategy::OrganizeInPlace, None));
    let plan = build_plan(&[], &rejects, &src, &s).unwrap();
    assert_eq!(plan.operations.len(), 1);
    assert!(plan.sidecars.is_empty());
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn non_utf8_names_get_a_sidecar() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let (_t, src, dst) = setup(&[]);
    let odd = src.join(OsString::from_vec(b"caf\xe9.jpg".to_vec()));
    write(&odd);
    let items = [rated(item(&odd, day(), &[]), 3, Label::None)];
    let s = with_sidecars(settings(Strategy::Copy, Some(&dst), ""));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    let expected = dst.join(OsString::from_vec(b"caf\xe9.xmp".to_vec()));
    assert_eq!(plan.sidecars[0].path, expected);
}

#[test]
fn plan_item_takes_rating_and_label_from_the_row() {
    let mut r = row(Path::new("/x/a.jpg"), Decision::Keep, "t");
    r.rating = Rating::new(5).unwrap();
    r.label = Label::Purple;
    let items = keep_items(&[r], |_| None);
    assert_eq!(items[0].rating.stars(), 5);
    assert_eq!(items[0].label, Label::Purple);
}

#[test]
fn an_existing_sidecar_with_other_letter_case_is_the_merge_target() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    fs::write(
        dst.join("a.XMP"),
        b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"/></x:xmpmeta>",
    )
    .unwrap();
    let items = [rated(item(&src.join("a.jpg"), day(), &[]), 2, Label::None)];
    let s = with_sidecars(settings(Strategy::Copy, Some(&dst), ""));
    let plan = build_plan(&items, &[], &src, &s).unwrap();
    assert_eq!(plan.sidecars.len(), 1);
    assert_eq!(plan.sidecars[0].path, dst.join("a.XMP"));
    assert!(matches!(plan.sidecars[0].base, SidecarBase::Merge { .. }));
}

#[cfg(unix)]
#[test]
fn a_sidecar_owned_by_someone_else_is_not_read() {
    let t = TempDir::new().unwrap();
    let path = t.path().join("a.xmp");
    fs::write(&path, b"<x/>").unwrap();
    let reason = sidecar::read_existing(&path, Some(u32::MAX - 1)).unwrap_err();
    assert_eq!(reason, SkipReason::SidecarNotOwned);
    assert!(sidecar::read_existing(&path, None).unwrap().is_some());
}

#[cfg(unix)]
#[test]
fn a_sidecar_owned_by_the_current_user_is_read() {
    let t = TempDir::new().unwrap();
    let path = t.path().join("a.xmp");
    fs::write(&path, b"<x/>").unwrap();
    let owner = rustix::process::geteuid().as_raw();
    assert!(
        sidecar::read_existing(&path, Some(owner))
            .unwrap()
            .is_some()
    );
}

fn old_sidecar(src: &Path) -> PathBuf {
    let path = src.join("a.xmp");
    let content = crate::xmp::render_sidecar(None, &crate::xmp::XmpMetadata::default()).unwrap();
    fs::write(&path, content).unwrap();
    path
}

#[test]
fn a_move_plans_the_existing_sidecar_even_with_nothing_to_write() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    let old = old_sidecar(&src);
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &with_sidecars(settings(Strategy::Move, Some(&dst), "")),
    )
    .unwrap();
    assert!(plan.sidecars.is_empty());
    assert_eq!(plan.sidecar_move_count(), 1);
    let moved = &plan.sidecar_moves[0];
    assert_eq!(moved.media, dst.join("a.jpg"));
    assert_eq!(moved.source, old);
    assert_eq!(moved.destination, dst.join("a.xmp"));
    assert!(old.exists());
}

#[test]
fn a_move_merges_into_the_moved_sidecar() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    old_sidecar(&src);
    let items = [rated(item(&src.join("a.jpg"), day(), &[]), 3, Label::None)];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &with_sidecars(settings(Strategy::Move, Some(&dst), "")),
    )
    .unwrap();
    assert_eq!(plan.sidecar_move_count(), 1);
    assert!(matches!(plan.sidecars[0].base, SidecarBase::Merge { .. }));
}

#[test]
fn a_move_plans_the_sidecar_move_with_sidecar_writing_off() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    old_sidecar(&src);
    let items = [rated(item(&src.join("a.jpg"), day(), &[]), 3, Label::None)];
    let plan = build_plan(&items, &[], &src, &settings(Strategy::Move, Some(&dst), "")).unwrap();
    assert_eq!(plan.sidecar_move_count(), 1);
    assert!(plan.sidecars.is_empty());
}

#[test]
fn a_copy_leaves_the_existing_sidecar_where_it_is() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    old_sidecar(&src);
    let items = [rated(item(&src.join("a.jpg"), day(), &[]), 3, Label::None)];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &with_sidecars(settings(Strategy::Copy, Some(&dst), "")),
    )
    .unwrap();
    assert_eq!(plan.sidecar_move_count(), 0);
    assert!(matches!(
        plan.sidecars[0].base,
        SidecarBase::FromSource { .. }
    ));
}

#[test]
fn organize_in_place_moves_the_sidecar_into_the_new_folder() {
    let (_t, src, _dst) = setup(&["a.jpg"]);
    old_sidecar(&src);
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::OrganizeInPlace, None, "{year}"),
    )
    .unwrap();
    assert_eq!(
        plan.sidecar_moves[0].destination,
        src.join("2024").join("a.xmp")
    );
}

#[test]
fn a_file_already_in_place_keeps_its_sidecar() {
    let (_t, src, _dst) = setup(&["a.jpg"]);
    old_sidecar(&src);
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::OrganizeInPlace, None, ""),
    )
    .unwrap();
    assert_eq!(plan.sidecar_move_count(), 0);
}

#[test]
fn a_sidecar_already_at_the_destination_is_not_replaced() {
    let (_t, src, dst) = setup(&["a.jpg"]);
    old_sidecar(&src);
    fs::write(dst.join("a.xmp"), b"<other/>").unwrap();
    let items = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(&items, &[], &src, &settings(Strategy::Move, Some(&dst), "")).unwrap();
    assert_eq!(plan.sidecar_move_count(), 0);
    assert!(
        plan.sidecar_problems
            .iter()
            .any(|s| matches!(s.reason, SkipReason::SidecarNotMoved(_)))
    );
}

#[test]
fn a_rejected_file_takes_its_sidecar_along() {
    let (_t, src, _dst) = setup(&["a.jpg"]);
    old_sidecar(&src);
    let rejects = [item(&src.join("a.jpg"), day(), &[])];
    let plan = build_plan(
        &[],
        &rejects,
        &src,
        &settings(Strategy::Move, Some(&src), ""),
    )
    .unwrap();
    assert_eq!(
        plan.sidecar_moves[0].destination,
        src.join(REJECTED_DIR).join("a.xmp")
    );
}

#[test]
fn two_files_sharing_a_base_name_move_only_one_sidecar() {
    let (_t, src, dst) = setup(&["a.jpg", "a.cr2"]);
    old_sidecar(&src);
    let items = [
        item(&src.join("a.jpg"), day(), &[]),
        item(&src.join("a.cr2"), day(), &[]),
    ];
    let plan = build_plan(&items, &[], &src, &settings(Strategy::Move, Some(&dst), "")).unwrap();
    assert_eq!(plan.sidecar_move_count(), 1);
    assert!(
        plan.sidecar_problems
            .iter()
            .any(|s| s.reason == SkipReason::SidecarShared)
    );
}

#[test]
fn one_sidecar_is_never_planned_to_move_to_two_destinations() {
    let (_t, src, _dst) = setup(&["a.jpg", "a.cr2"]);
    old_sidecar(&src);
    let items = [
        item(&src.join("a.jpg"), day(), &[]),
        item(&src.join("a.cr2"), CivilDate::new(2023, 1, 2), &[]),
    ];
    let plan = build_plan(
        &items,
        &[],
        &src,
        &settings(Strategy::OrganizeInPlace, None, "{year}"),
    )
    .unwrap();
    assert_eq!(plan.sidecar_move_count(), 1);
    assert!(
        plan.sidecar_problems
            .iter()
            .any(|s| s.reason == SkipReason::SidecarShared)
    );
}
