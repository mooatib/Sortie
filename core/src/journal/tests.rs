use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use tempfile::TempDir;

use super::*;
use crate::db;
use crate::plan::{OpKind, OperationPlan, PlannedOp};

struct FakeTrash {
    bin: PathBuf,
    trashed: RefCell<Vec<PathBuf>>,
}

impl FakeTrash {
    fn new(bin: &Path) -> Self {
        fs::create_dir_all(bin).expect("bin");
        Self {
            bin: bin.to_path_buf(),
            trashed: RefCell::new(Vec::new()),
        }
    }
}

impl Trash for FakeTrash {
    fn trash(&self, path: &Path) -> Result<(), TrashError> {
        let index = self.trashed.borrow().len();
        let target = self.bin.join(format!("{index}"));
        fs::rename(path, &target).map_err(|err| TrashError(err.to_string()))?;
        self.trashed.borrow_mut().push(path.to_path_buf());
        Ok(())
    }
}

struct Setup {
    dir: TempDir,
    conn: Connection,
    trash: FakeTrash,
}

impl Setup {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let trash = FakeTrash::new(&dir.path().join("bin"));
        fs::create_dir_all(dir.path().join("src")).expect("src");
        fs::create_dir_all(dir.path().join("out")).expect("out");
        Self {
            dir,
            conn: db::open_in_memory().expect("db"),
            trash,
        }
    }

    fn source(&self, name: &str, content: &[u8]) -> PathBuf {
        let path = self.dir.path().join("src").join(name);
        fs::write(&path, content).expect("write source");
        path
    }

    fn out(&self, relative: &str) -> PathBuf {
        self.dir.path().join("out").join(relative)
    }

    fn backups(&self) -> PathBuf {
        self.dir.path().join("backups")
    }

    fn run(&self, plan: &OperationPlan) -> RunReport {
        execute(
            plan,
            &self.conn,
            &self.trash,
            &self.backups(),
            &CancelFlag::new(),
            &mut |_| {},
        )
        .expect("execute")
    }
}

fn copy_op(source: &Path, destination: &Path) -> PlannedOp {
    PlannedOp {
        kind: OpKind::Copy,
        source: source.to_path_buf(),
        destination: destination.to_path_buf(),
        collision_suffixed: false,
    }
}

fn plan_of(ops: Vec<PlannedOp>, dirs: Vec<PathBuf>) -> OperationPlan {
    OperationPlan {
        operations: ops,
        sidecar_moves: Vec::new(),
        sidecars: Vec::new(),
        skipped: Vec::new(),
        sidecar_problems: Vec::new(),
        dirs_to_create: dirs,
    }
}

#[test]
fn copy_happy_path_creates_folders_and_records_everything() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let b = setup.source("b.jpg", b"beta");
    let folder = setup.out("2024");
    let plan = plan_of(
        vec![
            copy_op(&a, &folder.join("a.jpg")),
            copy_op(&b, &folder.join("b.jpg")),
        ],
        vec![folder.clone()],
    );
    let mut seen = Vec::new();
    let report = execute(
        &plan,
        &setup.conn,
        &setup.trash,
        &setup.backups(),
        &CancelFlag::new(),
        &mut |p| seen.push(p),
    )
    .expect("execute");
    assert_eq!(report.done, 2);
    assert!(report.failed.is_empty());
    assert!(!report.cancelled);
    assert_eq!(fs::read(folder.join("a.jpg")).expect("a"), b"alpha");
    assert_eq!(fs::read(folder.join("b.jpg")).expect("b"), b"beta");
    assert!(a.exists() && b.exists());
    assert_eq!(seen.len(), 2);
    assert_eq!((seen[1].finished, seen[1].total), (1, 2));
    let journal = Journal::new(&setup.conn);
    let ops = journal.ops_of(report.run_id).expect("ops");
    assert_eq!(ops.len(), 3);
    assert_eq!(ops[0].kind, JournalKind::Mkdir);
    assert!(ops.iter().all(|op| op.state == OpState::Done));
    assert_eq!(ops[1].size, Some(5));
    assert_eq!(
        journal.last_undoable_run().expect("last"),
        Some(report.run_id)
    );
}

#[test]
fn existing_destination_is_never_overwritten() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"new content");
    let target = setup.out("a.jpg");
    fs::write(&target, b"precious").expect("existing");
    let plan = plan_of(vec![copy_op(&a, &target)], vec![]);
    let report = setup.run(&plan);
    assert_eq!(report.done, 0);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(fs::read(&target).expect("read"), b"precious");
    let ops = Journal::new(&setup.conn)
        .ops_of(report.run_id)
        .expect("ops");
    assert_eq!(ops[0].state, OpState::Failed);
}

#[test]
fn cancel_mid_run_keeps_copies_and_undo_removes_them() {
    let setup = Setup::new();
    let sources: Vec<PathBuf> = (0..4)
        .map(|i| setup.source(&format!("{i}.jpg"), format!("file {i}").as_bytes()))
        .collect();
    let ops = sources
        .iter()
        .enumerate()
        .map(|(i, s)| copy_op(s, &setup.out(&format!("{i}.jpg"))))
        .collect();
    let plan = plan_of(ops, vec![]);
    let cancel = CancelFlag::new();
    let flag = cancel.clone();
    let report = execute(
        &plan,
        &setup.conn,
        &setup.trash,
        &setup.backups(),
        &cancel,
        &mut |p| {
            if p.finished == 2 {
                flag.cancel();
            }
        },
    )
    .expect("execute");
    assert!(report.cancelled);
    assert_eq!(report.done, 3);
    assert!(setup.out("0.jpg").exists() && setup.out("2.jpg").exists());
    assert!(!setup.out("3.jpg").exists());
    let journal = Journal::new(&setup.conn);
    assert_eq!(
        journal.run_state(report.run_id).expect("s"),
        Some(RunState::Cancelled)
    );
    assert_eq!(
        journal.last_undoable_run().expect("last"),
        Some(report.run_id)
    );

    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.undone, 3);
    assert!(undo.problems.is_empty());
    assert!(!setup.out("0.jpg").exists());
    assert!(sources.iter().all(|s| s.exists()));
    assert_eq!(
        journal.run_state(report.run_id).expect("s"),
        Some(RunState::Undone)
    );
    assert_eq!(journal.last_undoable_run().expect("last"), None);
}

#[test]
fn undo_refuses_a_modified_copy_and_treats_a_missing_one_as_undone() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let b = setup.source("b.jpg", b"beta");
    let c = setup.source("c.jpg", b"gamma");
    let plan = plan_of(
        vec![
            copy_op(&a, &setup.out("a.jpg")),
            copy_op(&b, &setup.out("b.jpg")),
            copy_op(&c, &setup.out("c.jpg")),
        ],
        vec![],
    );
    let report = setup.run(&plan);
    fs::write(setup.out("a.jpg"), b"edited by the user").expect("edit");
    fs::remove_file(setup.out("b.jpg")).expect("remove");
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.undone, 2);
    assert_eq!(undo.problems.len(), 1);
    assert_eq!(undo.problems[0].1, "modified since copy");
    assert_eq!(
        fs::read(setup.out("a.jpg")).expect("a"),
        b"edited by the user"
    );
    assert!(!setup.out("c.jpg").exists());
    assert_eq!(
        Journal::new(&setup.conn)
            .run_state(report.run_id)
            .expect("s"),
        Some(RunState::PartlyUndone)
    );
}

#[test]
fn a_partly_undone_run_can_be_retried_after_the_conflict_is_resolved() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let b = setup.source("b.jpg", b"beta");
    let plan = plan_of(
        vec![
            copy_op(&a, &setup.out("a.jpg")),
            copy_op(&b, &setup.out("b.jpg")),
        ],
        vec![],
    );
    let report = setup.run(&plan);
    fs::write(setup.out("a.jpg"), b"edited").expect("edit");
    let first = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(first.problems.len(), 1);
    let journal = Journal::new(&setup.conn);
    assert_eq!(
        journal.last_undoable_run().expect("last"),
        Some(report.run_id)
    );
    fs::write(setup.out("a.jpg"), b"alpha").expect("restore");
    let second = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo again");
    assert_eq!(second.undone, 1);
    assert!(second.problems.is_empty());
    assert!(!setup.out("a.jpg").exists());
    assert_eq!(
        journal.run_state(report.run_id).expect("s"),
        Some(RunState::Undone)
    );
    assert_eq!(journal.last_undoable_run().expect("last"), None);
}

#[test]
fn undo_counts_an_already_removed_folder_as_undone() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let folder = setup.out("made");
    let plan = plan_of(
        vec![copy_op(&a, &folder.join("a.jpg"))],
        vec![folder.clone()],
    );
    let report = setup.run(&plan);
    fs::remove_dir_all(&folder).expect("remove");
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.undone, 2);
    assert!(undo.problems.is_empty());
    assert_eq!(
        Journal::new(&setup.conn)
            .run_state(report.run_id)
            .expect("s"),
        Some(RunState::Undone)
    );
}

#[test]
fn undo_removes_only_empty_created_folders() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let outer = setup.out("outer");
    let inner = outer.join("inner");
    let plan = plan_of(
        vec![copy_op(&a, &inner.join("a.jpg"))],
        vec![outer.clone(), inner.clone()],
    );
    let report = setup.run(&plan);
    fs::write(outer.join("user-file.txt"), b"mine").expect("user file");
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert!(!inner.exists());
    assert!(outer.join("user-file.txt").exists());
    assert_eq!(undo.undone, 2);
    assert_eq!(undo.problems.len(), 1);
}

#[test]
fn preexisting_folder_is_skipped_and_survives_undo() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let folder = setup.out("existing");
    fs::create_dir(&folder).expect("dir");
    let plan = plan_of(
        vec![copy_op(&a, &folder.join("a.jpg"))],
        vec![folder.clone()],
    );
    let report = setup.run(&plan);
    assert_eq!(report.done, 1);
    undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert!(folder.is_dir());
    assert!(!folder.join("a.jpg").exists());
}

#[test]
fn vanished_source_is_a_per_file_error_and_the_run_continues() {
    let setup = Setup::new();
    let gone = setup.dir.path().join("src").join("gone.jpg");
    let b = setup.source("b.jpg", b"beta");
    let plan = plan_of(
        vec![
            copy_op(&gone, &setup.out("gone.jpg")),
            copy_op(&b, &setup.out("b.jpg")),
        ],
        vec![],
    );
    let report = setup.run(&plan);
    assert_eq!(report.done, 1);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].0, gone);
    assert!(!setup.out("gone.jpg").exists());
    assert!(setup.out("b.jpg").exists());
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn non_utf8_names_are_copied_and_journaled() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let setup = Setup::new();
    let name = OsStr::from_bytes(b"caf\xe9\xff.jpg");
    let source = setup.dir.path().join("src").join(name);
    fs::write(&source, b"odd").expect("write");
    let destination = setup.out("").join(name);
    let plan = plan_of(vec![copy_op(&source, &destination)], vec![]);
    let report = setup.run(&plan);
    assert_eq!(report.done, 1);
    let ops = Journal::new(&setup.conn)
        .ops_of(report.run_id)
        .expect("ops");
    assert_eq!(ops[0].destination, destination);
    undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert!(!destination.exists());
}

#[cfg(unix)]
#[test]
fn unreadable_source_is_a_per_file_error() {
    use std::os::unix::fs::PermissionsExt;
    let setup = Setup::new();
    let locked = setup.source("locked.jpg", b"secret");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("chmod");
    if fs::File::open(&locked).is_ok() {
        return;
    }
    let plan = plan_of(vec![copy_op(&locked, &setup.out("locked.jpg"))], vec![]);
    let report = setup.run(&plan);
    assert_eq!(report.failed.len(), 1);
    assert!(!setup.out("locked.jpg").exists());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o644)).expect("chmod back");
}

fn move_op(source: &Path, destination: &Path) -> PlannedOp {
    PlannedOp {
        kind: OpKind::Move,
        ..copy_op(source, destination)
    }
}

#[test]
fn a_move_renames_the_file_and_undo_puts_it_back() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let folder = setup.out("2024");
    let plan = plan_of(
        vec![move_op(&a, &folder.join("a.jpg"))],
        vec![folder.clone()],
    );
    let report = setup.run(&plan);
    assert_eq!(report.done, 1);
    assert!(report.failed.is_empty());
    assert!(!a.exists());
    assert_eq!(fs::read(folder.join("a.jpg")).expect("moved"), b"alpha");
    let journal = Journal::new(&setup.conn);
    let ops = journal.ops_of(report.run_id).expect("ops");
    assert_eq!(ops[1].kind, JournalKind::Move);
    assert_eq!(ops[1].state, OpState::Done);
    let kind: String = setup
        .conn
        .query_row("SELECT kind FROM runs", [], |r| r.get(0))
        .expect("kind");
    assert_eq!(kind, "move");

    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.undone, 2);
    assert!(undo.problems.is_empty());
    assert_eq!(fs::read(&a).expect("restored"), b"alpha");
    assert!(!folder.exists());
    assert_eq!(
        journal.run_state(report.run_id).expect("s"),
        Some(RunState::Undone)
    );
}

#[test]
fn organize_in_place_moves_inside_the_source_folder_and_undoes() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let b = setup.source("b.jpg", b"beta");
    let folder = setup.dir.path().join("src").join("sorted");
    let plan = plan_of(
        vec![
            move_op(&a, &folder.join("a.jpg")),
            move_op(&b, &folder.join("b.jpg")),
        ],
        vec![folder.clone()],
    );
    let report = setup.run(&plan);
    assert_eq!(report.done, 2);
    assert!(folder.join("a.jpg").exists() && folder.join("b.jpg").exists());
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert!(undo.problems.is_empty());
    assert!(a.exists() && b.exists());
    assert!(!folder.exists());
}

#[test]
fn a_move_never_overwrites_an_existing_destination() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"new content");
    let target = setup.out("a.jpg");
    fs::write(&target, b"precious").expect("existing");
    let report = setup.run(&plan_of(vec![move_op(&a, &target)], vec![]));
    assert_eq!(report.done, 0);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(fs::read(&target).expect("read"), b"precious");
    assert_eq!(fs::read(&a).expect("source"), b"new content");
}

#[test]
fn a_move_of_a_vanished_source_is_a_per_file_error() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let gone = setup.dir.path().join("src").join("gone.jpg");
    let plan = plan_of(
        vec![
            move_op(&gone, &setup.out("gone.jpg")),
            move_op(&a, &setup.out("a.jpg")),
        ],
        vec![],
    );
    let report = setup.run(&plan);
    assert_eq!(report.done, 1);
    assert_eq!(report.failed.len(), 1);
}

#[test]
fn undo_of_a_move_refuses_when_the_original_location_is_occupied() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let report = setup.run(&plan_of(vec![move_op(&a, &setup.out("a.jpg"))], vec![]));
    fs::write(&a, b"someone else").expect("occupy");
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.undone, 0);
    assert_eq!(undo.problems.len(), 1);
    assert!(undo.problems[0].1.contains("occupied"));
    assert_eq!(fs::read(&a).expect("kept"), b"someone else");
    assert_eq!(fs::read(setup.out("a.jpg")).expect("kept"), b"alpha");
    assert_eq!(
        Journal::new(&setup.conn)
            .run_state(report.run_id)
            .expect("s"),
        Some(RunState::PartlyUndone)
    );
}

#[test]
fn undo_of_a_move_reports_a_file_that_is_no_longer_there() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let report = setup.run(&plan_of(vec![move_op(&a, &setup.out("a.jpg"))], vec![]));
    fs::remove_file(setup.out("a.jpg")).expect("remove");
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.problems.len(), 1);
    assert!(!a.exists());
}

#[test]
fn undo_of_a_move_refuses_a_file_replaced_at_the_destination() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let report = setup.run(&plan_of(vec![move_op(&a, &setup.out("a.jpg"))], vec![]));
    let journal = Journal::new(&setup.conn);
    let ops = journal.ops_of(report.run_id).expect("ops");
    assert_eq!(ops[0].size, Some(5));
    assert_eq!(ops[0].hash, Some(*blake3::hash(b"alpha").as_bytes()));
    fs::write(setup.out("a.jpg"), b"other").expect("replace");
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.undone, 0);
    assert_eq!(undo.problems.len(), 1);
    assert!(undo.problems[0].1.contains("replaced"));
    assert!(!a.exists());
    assert_eq!(fs::read(setup.out("a.jpg")).expect("kept"), b"other");
    assert_eq!(
        journal.run_state(report.run_id).expect("s"),
        Some(RunState::PartlyUndone)
    );
}

#[test]
fn recovery_records_the_real_hash_of_a_recovered_move() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let target = setup.out("a.jpg");
    let run_id = interrupted_move(&setup, &a, &target);
    fs::rename(&a, &target).expect("rename");
    recover_interrupted(&setup.conn).expect("recover");
    let ops = Journal::new(&setup.conn).ops_of(run_id).expect("ops");
    assert_eq!(ops[0].hash, Some(*blake3::hash(b"alpha").as_bytes()));
    fs::write(&target, b"other").expect("replace");
    let undo = undo_run(run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.problems.len(), 1);
    assert!(!a.exists());
}

fn crossing(_: &Path, _: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::CrossesDevices.into())
}

#[test]
fn a_move_across_devices_copies_verifies_and_trashes_the_original() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let target = setup.out("a.jpg");
    let outcome = mv::move_with(&a, &target, &setup.trash, &crossing).expect("move");
    assert!(outcome.across_devices);
    assert_eq!(outcome.size, 5);
    assert_eq!(fs::read(&target).expect("copy"), b"alpha");
    assert!(!a.exists());
    assert_eq!(setup.trash.trashed.borrow().as_slice(), [a]);
}

#[test]
fn a_cross_device_move_leaves_only_the_original_when_the_trash_fails() {
    struct BrokenTrash;
    impl Trash for BrokenTrash {
        fn trash(&self, _: &Path) -> Result<(), TrashError> {
            Err(TrashError("no trash here".to_string()))
        }
    }
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let target = setup.out("a.jpg");
    let result = mv::move_with(&a, &target, &BrokenTrash, &crossing);
    assert!(matches!(result, Err(MoveError::OriginalKept(_))));
    assert!(a.exists() && !target.exists());
}

#[test]
fn a_cross_device_move_never_overwrites() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let target = setup.out("a.jpg");
    fs::write(&target, b"precious").expect("existing");
    let result = mv::move_with(&a, &target, &setup.trash, &crossing);
    assert!(matches!(result, Err(MoveError::DestinationExists)));
    assert_eq!(fs::read(&target).expect("read"), b"precious");
    assert!(a.exists());
}

#[cfg(unix)]
#[test]
fn a_symlink_is_not_moved_across_devices() {
    let setup = Setup::new();
    let real = setup.source("real.jpg", b"alpha");
    let link = setup.dir.path().join("src").join("link.jpg");
    std::os::unix::fs::symlink(&real, &link).expect("symlink");
    let result = mv::move_with(&link, &setup.out("link.jpg"), &setup.trash, &crossing);
    assert!(matches!(result, Err(MoveError::LinkAcrossDevices)));
    assert!(link.exists());
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn a_move_handles_non_utf8_names_and_undoes() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let setup = Setup::new();
    let name = OsStr::from_bytes(b"caf\xe9.jpg");
    let a = setup.source("placeholder.jpg", b"alpha");
    let odd = a.with_file_name(name);
    fs::rename(&a, &odd).expect("rename");
    let target = setup.out("caf\u{e9}.jpg");
    let report = setup.run(&plan_of(vec![move_op(&odd, &target)], vec![]));
    assert_eq!(report.done, 1);
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert!(undo.problems.is_empty());
    assert!(odd.exists());
}

fn interrupted_move(setup: &Setup, source: &Path, destination: &Path) -> i64 {
    let plan = plan_of(vec![move_op(source, destination)], vec![]);
    let journal = Journal::new(&setup.conn);
    let run_id = journal.begin_run(&plan).expect("begin");
    let ops = journal.ops_of(run_id).expect("ops");
    journal.mark_started(ops[0].id).expect("started");
    run_id
}

#[test]
fn recovery_completes_a_move_that_only_exists_at_the_destination() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let target = setup.out("a.jpg");
    let run_id = interrupted_move(&setup, &a, &target);
    fs::rename(&a, &target).expect("rename");
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!(report.completed, 1);
    let ops = Journal::new(&setup.conn).ops_of(run_id).expect("ops");
    assert_eq!(ops[0].state, OpState::Done);
    let undo = undo_run(run_id, &setup.conn, &setup.trash).expect("undo");
    assert!(undo.problems.is_empty());
    assert!(a.exists());
}

#[test]
fn recovery_fails_a_move_that_never_happened_and_deletes_nothing() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let run_id = interrupted_move(&setup, &a, &setup.out("a.jpg"));
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!(report.failed, 1);
    assert!(a.exists());
    let ops = Journal::new(&setup.conn).ops_of(run_id).expect("ops");
    assert_eq!(ops[0].state, OpState::Failed);
}

#[test]
fn recovery_keeps_both_files_when_a_move_left_them_in_two_places() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let target = setup.out("a.jpg");
    let run_id = interrupted_move(&setup, &a, &target);
    fs::write(&target, b"alp").expect("partial");
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!(report.failed, 1);
    assert!(a.exists() && target.exists());
    let ops = Journal::new(&setup.conn).ops_of(run_id).expect("ops");
    assert_eq!(ops[0].state, OpState::Failed);
}

fn interrupted_run(setup: &Setup, source: &Path, destination: &Path) -> i64 {
    let plan = plan_of(vec![copy_op(source, destination)], vec![]);
    let journal = Journal::new(&setup.conn);
    let run_id = journal.begin_run(&plan).expect("begin");
    let ops = journal.ops_of(run_id).expect("ops");
    journal.mark_started(ops[0].id).expect("started");
    run_id
}

#[test]
fn recovery_marks_a_started_op_with_no_destination_failed() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let run_id = interrupted_run(&setup, &a, &setup.out("a.jpg"));
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!(
        report,
        RecoverReport {
            completed: 0,
            failed: 1
        }
    );
    let journal = Journal::new(&setup.conn);
    assert_eq!(
        journal.ops_of(run_id).expect("ops")[0].state,
        OpState::Failed
    );
    assert_eq!(
        journal.run_state(run_id).expect("s"),
        Some(RunState::Cancelled)
    );
}

#[test]
fn recovery_completes_a_started_op_whose_copy_is_intact() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let destination = setup.out("a.jpg");
    fs::write(&destination, b"alpha").expect("complete copy");
    let run_id = interrupted_run(&setup, &a, &destination);
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!(
        report,
        RecoverReport {
            completed: 1,
            failed: 0
        }
    );
    assert!(destination.exists());
    let journal = Journal::new(&setup.conn);
    let ops = journal.ops_of(run_id).expect("ops");
    assert_eq!(ops[0].state, OpState::Done);
    assert_eq!(ops[0].size, Some(5));
    let undo = undo_run(run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.undone, 1);
}

#[test]
fn recovery_leaves_a_mismatched_destination_untouched() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha beta gamma");
    let destination = setup.out("a.jpg");
    fs::write(&destination, b"alpha").expect("partial copy");
    let run_id = interrupted_run(&setup, &a, &destination);
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!(
        report,
        RecoverReport {
            completed: 0,
            failed: 1
        }
    );
    assert_eq!(fs::read(&destination).expect("kept"), b"alpha");
    assert!(setup.trash.trashed.borrow().is_empty());
    assert!(a.exists());
    let ops = Journal::new(&setup.conn).ops_of(run_id).expect("ops");
    assert_eq!(ops[0].state, OpState::Failed);
    assert!(ops[0].error.is_some());
}

#[test]
fn recovery_leaves_the_destination_when_the_source_is_gone() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let destination = setup.out("a.jpg");
    fs::write(&destination, b"alpha").expect("copy");
    let run_id = interrupted_run(&setup, &a, &destination);
    fs::remove_file(&a).expect("remove source");
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!(report.failed, 1);
    assert_eq!(fs::read(&destination).expect("kept"), b"alpha");
    let ops = Journal::new(&setup.conn).ops_of(run_id).expect("ops");
    assert_eq!(ops[0].state, OpState::Failed);
}

fn created_run(setup: &Setup, source: &Path, destination: &Path) -> i64 {
    let run_id = interrupted_run(setup, source, destination);
    let journal = Journal::new(&setup.conn);
    let ops = journal.ops_of(run_id).expect("ops");
    journal.mark_created(ops[0].id).expect("created");
    run_id
}

#[test]
fn recovery_removes_a_partial_copy_the_journal_proved_it_created() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha beta gamma");
    let destination = setup.out("a.jpg");
    fs::write(&destination, b"alpha").expect("partial copy");
    let run_id = created_run(&setup, &a, &destination);
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!(
        report,
        RecoverReport {
            completed: 0,
            failed: 1
        }
    );
    assert!(!destination.exists());
    assert!(a.exists());
    let ops = Journal::new(&setup.conn).ops_of(run_id).expect("ops");
    assert_eq!(ops[0].state, OpState::Failed);
}

#[test]
fn recovery_completes_a_created_copy_that_is_intact() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let destination = setup.out("a.jpg");
    fs::write(&destination, b"alpha").expect("complete copy");
    let run_id = created_run(&setup, &a, &destination);
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!(report.completed, 1);
    assert!(destination.exists());
    let undo = undo_run(run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.undone, 1);
}

#[test]
fn recovery_keeps_a_created_copy_it_cannot_verify_because_the_source_is_gone() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let destination = setup.out("a.jpg");
    fs::write(&destination, b"alpha").expect("copy");
    let run_id = created_run(&setup, &a, &destination);
    fs::remove_file(&a).expect("remove source");
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!(report.failed, 1);
    assert_eq!(fs::read(&destination).expect("kept"), b"alpha");
    let ops = Journal::new(&setup.conn).ops_of(run_id).expect("ops");
    assert_eq!(ops[0].state, OpState::Failed);
}

#[test]
fn recovery_marks_a_created_copy_with_no_destination_failed() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let run_id = created_run(&setup, &a, &setup.out("a.jpg"));
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!(report.failed, 1);
    let ops = Journal::new(&setup.conn).ops_of(run_id).expect("ops");
    assert_eq!(ops[0].state, OpState::Failed);
}

#[test]
fn copy_file_with_reports_creation_before_any_data_is_written() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let target = setup.out("a.jpg");
    let mut seen_len = None;
    copy_file_with(&a, &target, &mut || {
        seen_len = Some(fs::metadata(&target)?.len());
        Ok(())
    })
    .expect("copy");
    assert_eq!(seen_len, Some(0));
    assert_eq!(fs::read(&target).expect("read"), b"alpha");
}

#[test]
fn copy_file_with_removes_the_new_file_when_the_creation_hook_fails() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let target = setup.out("a.jpg");
    let result = copy_file_with(&a, &target, &mut || {
        Err(std::io::Error::other("journal down"))
    });
    assert!(matches!(result, Err(CopyError::Destination(_))));
    assert!(!target.exists());
}

#[test]
fn copy_file_with_does_not_call_the_hook_when_the_destination_exists() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let target = setup.out("a.jpg");
    fs::write(&target, b"keep").expect("existing");
    let mut called = false;
    let result = copy_file_with(&a, &target, &mut || {
        called = true;
        Ok(())
    });
    assert!(matches!(result, Err(CopyError::DestinationExists)));
    assert!(!called);
    assert_eq!(fs::read(&target).expect("read"), b"keep");
}

#[test]
fn a_finished_copy_run_leaves_no_op_in_the_created_state() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let plan = plan_of(vec![copy_op(&a, &setup.out("a.jpg"))], vec![]);
    let report = execute(
        &plan,
        &setup.conn,
        &setup.trash,
        &setup.dir.path().join("backups"),
        &CancelFlag::new(),
        &mut |_| {},
    )
    .expect("run");
    let ops = Journal::new(&setup.conn)
        .ops_of(report.run_id)
        .expect("ops");
    assert!(ops.iter().all(|op| op.state == OpState::Done));
}

#[test]
fn copy_file_refuses_to_replace_and_leaves_the_existing_file_alone() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let target = setup.out("a.jpg");
    fs::write(&target, b"keep").expect("existing");
    assert!(matches!(
        copy_file(&a, &target),
        Err(CopyError::DestinationExists)
    ));
    assert_eq!(fs::read(&target).expect("read"), b"keep");
}

#[test]
fn copy_preserves_the_source_modification_time() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let past = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    fs::File::options()
        .write(true)
        .open(&a)
        .expect("open")
        .set_modified(past)
        .expect("set mtime");
    let target = setup.out("a.jpg");
    copy_file(&a, &target).expect("copy");
    let copied = fs::metadata(&target)
        .expect("meta")
        .modified()
        .expect("mtime");
    assert_eq!(copied, past);
}

#[test]
fn a_source_less_op_is_reported_as_failed() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let plan = plan_of(vec![copy_op(&a, &setup.out("a.jpg"))], vec![]);
    let journal = Journal::new(&setup.conn);
    let run_id = journal.begin_run(&plan).expect("begin");
    setup
        .conn
        .execute("UPDATE journal_ops SET source = NULL", [])
        .expect("clear source");
    let ops = journal.ops_of(run_id).expect("ops");
    let mut report = RunReport {
        run_id,
        done: 0,
        sidecars: 0,
        sidecar_moves: 0,
        failed: Vec::new(),
        cancelled: false,
    };
    run::transfer_one(&journal, &setup.trash, &ops[0], &mut report).expect("transfer_one");
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].0, setup.out("a.jpg"));
}

#[test]
fn the_default_move_never_replaces_an_existing_file() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let target = setup.out("a.jpg");
    fs::write(&target, b"precious").expect("existing");
    let result = move_file(&a, &target, &setup.trash);
    assert!(matches!(result, Err(MoveError::DestinationExists)));
    assert_eq!(fs::read(&target).expect("read"), b"precious");
    assert!(a.exists());
}

fn reject_plan(setup: &Setup, names: &[&str]) -> (Vec<PathBuf>, OperationPlan) {
    let src = setup.dir.path().join("src");
    let rejects: Vec<crate::plan::PlanItem> = names
        .iter()
        .map(|name| crate::plan::PlanItem {
            path: src.join(name),
            date: None,
            tags: crate::tags::TagSet::default(),
            rating: crate::tags::Rating::default(),
            label: crate::tags::Label::None,
        })
        .collect();
    let settings = crate::plan::OutputSettings {
        strategy: crate::plan::Strategy::OrganizeInPlace,
        ..crate::plan::OutputSettings::default()
    };
    let plan = crate::plan::build_plan(&[], &rejects, &src, &settings).expect("plan");
    (rejects.into_iter().map(|i| i.path).collect(), plan)
}

#[test]
fn rejects_are_executed_into_rejected_and_undone() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let (_, plan) = reject_plan(&setup, &["a.jpg"]);
    let rejected = setup.dir.path().join("src").join("_rejected");
    let report = setup.run(&plan);
    assert_eq!(report.done, 1);
    assert!(!a.exists());
    assert_eq!(fs::read(rejected.join("a.jpg")).expect("moved"), b"alpha");
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert!(undo.problems.is_empty());
    assert_eq!(fs::read(&a).expect("restored"), b"alpha");
    assert!(!rejected.exists());
}

#[test]
fn undo_of_a_reject_refuses_when_the_original_place_is_occupied() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let (_, plan) = reject_plan(&setup, &["a.jpg"]);
    let rejected = setup.dir.path().join("src").join("_rejected");
    let report = setup.run(&plan);
    fs::write(&a, b"someone else").expect("occupy");
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert!(undo.problems.iter().any(|p| p.1.contains("occupied")));
    assert_eq!(fs::read(&a).expect("kept"), b"someone else");
    assert_eq!(fs::read(rejected.join("a.jpg")).expect("kept"), b"alpha");
}

#[test]
fn a_reject_that_vanishes_after_planning_is_a_per_file_error() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let b = setup.source("b.jpg", b"beta");
    let (_, plan) = reject_plan(&setup, &["a.jpg", "b.jpg"]);
    fs::remove_file(&a).expect("vanish");
    let report = setup.run(&plan);
    assert_eq!(report.failed.len(), 1);
    assert!(!b.exists());
    assert!(
        setup
            .dir
            .path()
            .join("src")
            .join("_rejected")
            .join("b.jpg")
            .exists()
    );
}

fn new_sidecar(media: &Path, content: &[u8]) -> crate::plan::PlannedSidecar {
    crate::plan::PlannedSidecar {
        media: media.to_path_buf(),
        path: media.with_extension("xmp"),
        content: content.to_vec(),
        base: crate::plan::SidecarBase::New,
    }
}

fn merge_sidecar(media: &Path, previous: &[u8], content: &[u8]) -> crate::plan::PlannedSidecar {
    crate::plan::PlannedSidecar {
        base: crate::plan::SidecarBase::Merge {
            previous_hash: *blake3::hash(previous).as_bytes(),
        },
        ..new_sidecar(media, content)
    }
}

fn plan_with_sidecars(
    ops: Vec<PlannedOp>,
    sidecars: Vec<crate::plan::PlannedSidecar>,
) -> OperationPlan {
    OperationPlan {
        operations: ops,
        sidecar_moves: Vec::new(),
        sidecars,
        skipped: Vec::new(),
        sidecar_problems: Vec::new(),
        dirs_to_create: Vec::new(),
    }
}

fn sidecar_ops(setup: &Setup, run_id: i64) -> Vec<JournalOp> {
    Journal::new(&setup.conn)
        .ops_of(run_id)
        .expect("ops")
        .into_iter()
        .filter(|op| op.kind == JournalKind::Sidecar)
        .collect()
}

fn leftover_temp_files(dir: &Path) -> usize {
    fs::read_dir(dir)
        .expect("read dir")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .count()
}

#[test]
fn a_sidecar_is_written_after_its_media_and_journaled() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let media = setup.out("a.jpg");
    let plan = plan_with_sidecars(
        vec![copy_op(&a, &media)],
        vec![new_sidecar(&media, b"<xmp/>")],
    );
    let report = setup.run(&plan);
    assert_eq!((report.done, report.sidecars), (1, 1));
    assert!(report.failed.is_empty());
    assert_eq!(fs::read(setup.out("a.xmp")).expect("sidecar"), b"<xmp/>");
    assert_eq!(leftover_temp_files(&setup.dir.path().join("out")), 0);
    let ops = sidecar_ops(&setup, report.run_id);
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0].state, OpState::Done);
    assert_eq!(ops[0].destination, setup.out("a.xmp"));
    assert_eq!(ops[0].source, None);
    assert_eq!(ops[0].size, Some(6));
    assert_eq!(ops[0].hash, Some(*blake3::hash(b"<xmp/>").as_bytes()));
}

#[test]
fn undo_trashes_a_created_sidecar_and_its_media() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let media = setup.out("a.jpg");
    let plan = plan_with_sidecars(
        vec![copy_op(&a, &media)],
        vec![new_sidecar(&media, b"<xmp/>")],
    );
    let report = setup.run(&plan);
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.undone, 2);
    assert!(undo.problems.is_empty());
    assert!(!setup.out("a.xmp").exists());
    assert!(!media.exists());
    assert!(setup.trash.trashed.borrow().contains(&setup.out("a.xmp")));
    assert_eq!(sidecar_ops(&setup, report.run_id)[0].state, OpState::Undone);
}

#[test]
fn a_move_with_a_sidecar_undoes_back_to_the_original_state() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let media = setup.out("a.jpg");
    let mut op = copy_op(&a, &media);
    op.kind = OpKind::Move;
    let plan = plan_with_sidecars(vec![op], vec![new_sidecar(&media, b"<xmp/>")]);
    let report = setup.run(&plan);
    assert!(!a.exists());
    undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(fs::read(&a).expect("restored"), b"alpha");
    assert!(!setup.out("a.xmp").exists());
}

#[test]
fn a_sidecar_from_the_source_leaves_the_source_sidecar_alone() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let old = setup.source("a.xmp", b"<old/>");
    let media = setup.out("a.jpg");
    let mut sidecar = new_sidecar(&media, b"<merged/>");
    sidecar.base = crate::plan::SidecarBase::FromSource {
        path: old.clone(),
        hash: *blake3::hash(b"<old/>").as_bytes(),
    };
    let plan = plan_with_sidecars(vec![copy_op(&a, &media)], vec![sidecar]);
    let report = setup.run(&plan);
    assert_eq!(report.sidecars, 1);
    assert_eq!(fs::read(setup.out("a.xmp")).expect("new"), b"<merged/>");
    assert_eq!(fs::read(&old).expect("old"), b"<old/>");
}

#[test]
fn merging_backs_up_the_previous_sidecar_and_undo_restores_it() {
    let setup = Setup::new();
    let media = setup.out("a.jpg");
    fs::write(&media, b"alpha").expect("media");
    fs::write(setup.out("a.xmp"), b"<old/>").expect("old sidecar");
    let plan = plan_with_sidecars(
        Vec::new(),
        vec![merge_sidecar(&media, b"<old/>", b"<merged/>")],
    );
    let report = setup.run(&plan);
    assert_eq!(report.sidecars, 1);
    assert_eq!(fs::read(setup.out("a.xmp")).expect("merged"), b"<merged/>");
    let ops = sidecar_ops(&setup, report.run_id);
    let backup = ops[0].source.clone().expect("backup recorded");
    assert!(backup.starts_with(setup.backups()));
    assert_eq!(fs::read(&backup).expect("backup"), b"<old/>");
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert!(undo.problems.is_empty());
    assert_eq!(fs::read(setup.out("a.xmp")).expect("restored"), b"<old/>");
    assert!(!backup.exists());
    assert_eq!(leftover_temp_files(&setup.dir.path().join("out")), 0);
}

#[test]
fn undo_refuses_a_sidecar_modified_since_it_was_written() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let media = setup.out("a.jpg");
    let plan = plan_with_sidecars(
        vec![copy_op(&a, &media)],
        vec![new_sidecar(&media, b"<xmp/>")],
    );
    let report = setup.run(&plan);
    fs::write(setup.out("a.xmp"), b"edited by hand").expect("edit");
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.problems.len(), 1);
    assert_eq!(undo.problems[0].1, "modified since written");
    assert_eq!(
        fs::read(setup.out("a.xmp")).expect("kept"),
        b"edited by hand"
    );
    assert_eq!(
        sidecar_ops(&setup, report.run_id)[0].state,
        OpState::UndoFailed
    );
}

#[test]
fn undo_of_a_merge_refuses_when_the_merged_sidecar_was_modified() {
    let setup = Setup::new();
    let media = setup.out("a.jpg");
    fs::write(&media, b"alpha").expect("media");
    fs::write(setup.out("a.xmp"), b"<old/>").expect("old sidecar");
    let plan = plan_with_sidecars(
        Vec::new(),
        vec![merge_sidecar(&media, b"<old/>", b"<merged/>")],
    );
    let report = setup.run(&plan);
    fs::write(setup.out("a.xmp"), b"edited").expect("edit");
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.problems.len(), 1);
    assert_eq!(fs::read(setup.out("a.xmp")).expect("kept"), b"edited");
    let backup = sidecar_ops(&setup, report.run_id)[0]
        .source
        .clone()
        .expect("backup");
    assert!(backup.exists());
}

#[test]
fn a_merge_is_refused_when_the_sidecar_changed_since_planning() {
    let setup = Setup::new();
    let media = setup.out("a.jpg");
    fs::write(&media, b"alpha").expect("media");
    fs::write(setup.out("a.xmp"), b"<changed/>").expect("changed sidecar");
    let plan = plan_with_sidecars(
        Vec::new(),
        vec![merge_sidecar(&media, b"<old/>", b"<merged/>")],
    );
    let report = setup.run(&plan);
    assert_eq!(report.sidecars, 0);
    assert_eq!(report.failed.len(), 1);
    assert!(report.failed[0].1.contains("changed since"));
    assert_eq!(fs::read(setup.out("a.xmp")).expect("kept"), b"<changed/>");
    assert!(!setup.backups().exists() || fs::read_dir(setup.backups()).expect("dir").count() == 0);
    assert_eq!(sidecar_ops(&setup, report.run_id)[0].state, OpState::Failed);
}

#[test]
fn a_failed_media_op_skips_its_sidecar() {
    let setup = Setup::new();
    let missing = setup.dir.path().join("src").join("gone.jpg");
    let media = setup.out("gone.jpg");
    let plan = plan_with_sidecars(
        vec![copy_op(&missing, &media)],
        vec![new_sidecar(&media, b"<xmp/>")],
    );
    let report = setup.run(&plan);
    assert_eq!((report.done, report.sidecars), (0, 0));
    assert!(!setup.out("gone.xmp").exists());
    let ops = sidecar_ops(&setup, report.run_id);
    assert_eq!(ops[0].state, OpState::Skipped);
    assert_eq!(ops[0].error.as_deref(), Some("its file was not processed"));
}

#[test]
fn a_sidecar_never_overwrites_a_file_that_appeared_after_planning() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let media = setup.out("a.jpg");
    fs::write(setup.out("a.xmp"), b"someone else's").expect("appeared");
    let plan = plan_with_sidecars(
        vec![copy_op(&a, &media)],
        vec![new_sidecar(&media, b"<xmp/>")],
    );
    let report = setup.run(&plan);
    assert_eq!(report.sidecars, 0);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(
        fs::read(setup.out("a.xmp")).expect("kept"),
        b"someone else's"
    );
    assert_eq!(leftover_temp_files(&setup.dir.path().join("out")), 0);
    assert_eq!(sidecar_ops(&setup, report.run_id)[0].state, OpState::Failed);
}

#[test]
fn recovery_fails_a_started_sidecar_and_deletes_nothing() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let media = setup.out("a.jpg");
    fs::copy(&a, &media).expect("media");
    fs::write(setup.out("a.xmp"), b"half-written?").expect("sidecar");
    let plan = plan_with_sidecars(Vec::new(), vec![new_sidecar(&media, b"<xmp/>")]);
    let journal = Journal::new(&setup.conn);
    let run_id = journal.begin_run(&plan).expect("begin");
    let op = sidecar_ops(&setup, run_id).remove(0);
    journal.mark_started(op.id).expect("started");
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!((report.completed, report.failed), (0, 1));
    let after = sidecar_ops(&setup, run_id).remove(0);
    assert_eq!(after.state, OpState::Failed);
    assert_eq!(
        after.error.as_deref(),
        Some("interrupted: the sidecar was left as is")
    );
    assert_eq!(
        fs::read(setup.out("a.xmp")).expect("kept"),
        b"half-written?"
    );
    assert!(media.exists());
}

#[test]
fn a_sidecar_for_a_file_already_in_place_needs_no_media_op() {
    let setup = Setup::new();
    let media = setup.out("a.jpg");
    fs::write(&media, b"alpha").expect("media");
    let plan = plan_with_sidecars(Vec::new(), vec![new_sidecar(&media, b"<xmp/>")]);
    let report = setup.run(&plan);
    assert_eq!(report.sidecars, 1);
    assert_eq!(fs::read(setup.out("a.xmp")).expect("sidecar"), b"<xmp/>");
}

#[test]
fn recovery_completes_a_started_sidecar_whose_content_was_written_and_undo_restores_the_backup() {
    let setup = Setup::new();
    let media = setup.out("a.jpg");
    fs::write(&media, b"alpha").expect("media");
    fs::write(setup.out("a.xmp"), b"<old/>").expect("old sidecar");
    let plan = plan_with_sidecars(
        Vec::new(),
        vec![merge_sidecar(&media, b"<old/>", b"<merged/>")],
    );
    let journal = Journal::new(&setup.conn);
    let run_id = journal.begin_run(&plan).expect("begin");
    let op = sidecar_ops(&setup, run_id).remove(0);
    journal.mark_started(op.id).expect("started");
    fs::create_dir_all(setup.backups()).expect("backups");
    let backup = setup.backups().join("1-a.xmp");
    fs::write(&backup, b"<old/>").expect("backup");
    journal.set_source(op.id, &backup).expect("source");
    fs::write(setup.out("a.xmp"), b"<merged/>").expect("replaced");
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!((report.completed, report.failed), (1, 0));
    assert_eq!(sidecar_ops(&setup, run_id)[0].state, OpState::Done);
    let undo = undo_run(run_id, &setup.conn, &setup.trash).expect("undo");
    assert!(undo.problems.is_empty());
    assert_eq!(fs::read(setup.out("a.xmp")).expect("restored"), b"<old/>");
}

#[test]
fn recovery_removes_only_its_own_temp_file() {
    let setup = Setup::new();
    let media = setup.out("a.jpg");
    fs::write(&media, b"alpha").expect("media");
    let plan = plan_with_sidecars(Vec::new(), vec![new_sidecar(&media, b"<xmp/>")]);
    let journal = Journal::new(&setup.conn);
    let run_id = journal.begin_run(&plan).expect("begin");
    let op = sidecar_ops(&setup, run_id).remove(0);
    journal.mark_started(op.id).expect("started");
    let own = sidecar::temp_path_for(&setup.out("a.xmp"), op.id);
    let other = setup.out(".a.xmp.sortie-99999.tmp");
    let users = setup.out("notes.tmp");
    for path in [&own, &other, &users] {
        fs::write(path, b"x").expect("temp");
    }
    recover_interrupted(&setup.conn).expect("recover");
    assert!(!own.exists());
    assert!(other.exists());
    assert!(users.exists());
}

#[test]
fn a_source_sidecar_that_changed_since_planning_is_refused() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let old = setup.source("a.xmp", b"<changed/>");
    let media = setup.out("a.jpg");
    let mut sidecar = new_sidecar(&media, b"<merged/>");
    sidecar.base = crate::plan::SidecarBase::FromSource {
        path: old,
        hash: *blake3::hash(b"<old/>").as_bytes(),
    };
    let plan = plan_with_sidecars(vec![copy_op(&a, &media)], vec![sidecar]);
    let report = setup.run(&plan);
    assert_eq!((report.done, report.sidecars), (1, 0));
    assert_eq!(report.failed.len(), 1);
    assert!(!setup.out("a.xmp").exists());
    assert_eq!(leftover_temp_files(&setup.dir.path().join("out")), 0);
}

fn files_in(dir: &Path) -> usize {
    fs::read_dir(dir)
        .map(|entries| entries.count())
        .unwrap_or(0)
}

#[test]
fn sweep_keeps_the_backup_of_a_run_that_can_still_be_undone() {
    let setup = Setup::new();
    let media = setup.out("a.jpg");
    fs::write(&media, b"alpha").expect("media");
    fs::write(setup.out("a.xmp"), b"<old/>").expect("old sidecar");
    let plan = plan_with_sidecars(
        Vec::new(),
        vec![merge_sidecar(&media, b"<old/>", b"<merged/>")],
    );
    let report = setup.run(&plan);
    let swept = sweep_backups(&setup.conn, &setup.backups(), &setup.trash).expect("sweep");
    assert_eq!(swept.removed, 0);
    assert_eq!(files_in(&setup.backups()), 1);
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert!(undo.problems.is_empty());
    assert_eq!(fs::read(setup.out("a.xmp")).expect("restored"), b"<old/>");
}

#[test]
fn sweep_trashes_a_backup_no_operation_needs() {
    let setup = Setup::new();
    fs::create_dir_all(setup.backups()).expect("backups");
    let orphan = setup.backups().join("7-a.xmp");
    fs::write(&orphan, b"<old/>").expect("orphan");
    let swept = sweep_backups(&setup.conn, &setup.backups(), &setup.trash).expect("sweep");
    assert_eq!(swept.removed, 1);
    assert!(swept.problems.is_empty());
    assert!(!orphan.exists());
    assert_eq!(files_in(&setup.dir.path().join("bin")), 1);
}

#[test]
fn sweep_trashes_the_backup_of_a_failed_sidecar_but_keeps_the_sidecar() {
    let setup = Setup::new();
    let media = setup.out("a.jpg");
    fs::write(&media, b"alpha").expect("media");
    fs::write(setup.out("a.xmp"), b"<old/>").expect("old sidecar");
    let plan = plan_with_sidecars(
        Vec::new(),
        vec![merge_sidecar(&media, b"<old/>", b"<merged/>")],
    );
    let journal = Journal::new(&setup.conn);
    let run_id = journal.begin_run(&plan).expect("begin");
    let op = sidecar_ops(&setup, run_id).remove(0);
    fs::create_dir_all(setup.backups()).expect("backups");
    let backup = setup.backups().join("1-a.xmp");
    fs::write(&backup, b"<old/>").expect("backup");
    journal.set_source(op.id, &backup).expect("source");
    journal.mark_failed(op.id, "boom").expect("failed");
    journal
        .finish_run(run_id, RunState::Finished)
        .expect("finish");
    let swept = sweep_backups(&setup.conn, &setup.backups(), &setup.trash).expect("sweep");
    assert_eq!(swept.removed, 1);
    assert!(!backup.exists());
    assert_eq!(fs::read(setup.out("a.xmp")).expect("sidecar"), b"<old/>");
    assert!(media.exists());
}

#[test]
fn sweep_does_nothing_while_a_run_is_in_progress() {
    let setup = Setup::new();
    let plan = plan_of(Vec::new(), Vec::new());
    Journal::new(&setup.conn).begin_run(&plan).expect("begin");
    fs::create_dir_all(setup.backups()).expect("backups");
    let pending = setup.backups().join("1-a.xmp");
    fs::write(&pending, b"<old/>").expect("pending");
    let swept = sweep_backups(&setup.conn, &setup.backups(), &setup.trash).expect("sweep");
    assert_eq!(swept.removed, 0);
    assert!(pending.exists());
}

#[test]
fn sweep_ignores_a_missing_folder_and_subfolders() {
    let setup = Setup::new();
    let swept = sweep_backups(&setup.conn, &setup.backups(), &setup.trash).expect("sweep");
    assert_eq!(swept, SweepReport::default());
    let nested = setup.backups().join("keep");
    fs::create_dir_all(&nested).expect("nested");
    let swept = sweep_backups(&setup.conn, &setup.backups(), &setup.trash).expect("sweep");
    assert_eq!(swept.removed, 0);
    assert!(nested.exists());
}

fn move_with_old_sidecar(setup: &Setup) -> (PathBuf, PathBuf, OperationPlan) {
    let a = setup.source("a.jpg", b"alpha");
    let old = setup.source("a.xmp", b"<old/>");
    let media = setup.out("a.jpg");
    let mut plan = plan_of(vec![move_op(&a, &media)], vec![]);
    plan.sidecar_moves.push(crate::plan::PlannedSidecarMove {
        media: media.clone(),
        source: old.clone(),
        destination: setup.out("a.xmp"),
    });
    (a, old, plan)
}

#[test]
fn an_existing_sidecar_is_moved_along_and_undo_puts_it_back() {
    let setup = Setup::new();
    let (a, old, plan) = move_with_old_sidecar(&setup);
    let report = setup.run(&plan);
    assert_eq!((report.done, report.sidecar_moves), (1, 1));
    assert!(report.failed.is_empty());
    assert!(!old.exists());
    assert_eq!(fs::read(setup.out("a.xmp")).expect("moved"), b"<old/>");
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert!(undo.problems.is_empty());
    assert_eq!(fs::read(&a).expect("media"), b"alpha");
    assert_eq!(fs::read(&old).expect("sidecar"), b"<old/>");
    assert!(!setup.out("a.xmp").exists());
}

#[test]
fn a_moved_sidecar_is_merged_and_undo_restores_the_original_content() {
    let setup = Setup::new();
    let (a, old, mut plan) = move_with_old_sidecar(&setup);
    plan.sidecars
        .push(merge_sidecar(&setup.out("a.jpg"), b"<old/>", b"<merged/>"));
    let report = setup.run(&plan);
    assert_eq!((report.sidecar_moves, report.sidecars), (1, 1));
    assert!(!old.exists());
    assert_eq!(fs::read(setup.out("a.xmp")).expect("merged"), b"<merged/>");
    let undo = undo_run(report.run_id, &setup.conn, &setup.trash).expect("undo");
    assert!(undo.problems.is_empty());
    assert_eq!(fs::read(&a).expect("media"), b"alpha");
    assert_eq!(fs::read(&old).expect("sidecar"), b"<old/>");
    assert!(!setup.out("a.xmp").exists());
}

#[test]
fn a_sidecar_is_not_moved_when_its_media_failed() {
    let setup = Setup::new();
    let (a, old, plan) = move_with_old_sidecar(&setup);
    fs::remove_file(&a).expect("remove media");
    let report = setup.run(&plan);
    assert_eq!(report.sidecar_moves, 0);
    assert_eq!(fs::read(&old).expect("sidecar"), b"<old/>");
    let kinds: Vec<OpState> = Journal::new(&setup.conn)
        .ops_of(report.run_id)
        .expect("ops")
        .into_iter()
        .filter(|op| op.kind == JournalKind::SidecarMove)
        .map(|op| op.state)
        .collect();
    assert_eq!(kinds, vec![OpState::Skipped]);
}

#[test]
fn a_moved_sidecar_never_overwrites_a_file_that_appeared_after_planning() {
    let setup = Setup::new();
    let (_a, old, plan) = move_with_old_sidecar(&setup);
    fs::write(setup.out("a.xmp"), b"<other/>").expect("blocker");
    let report = setup.run(&plan);
    assert_eq!(report.sidecar_moves, 0);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(fs::read(&old).expect("sidecar"), b"<old/>");
    assert_eq!(fs::read(setup.out("a.xmp")).expect("blocker"), b"<other/>");
}

#[test]
fn recovery_completes_a_sidecar_move_that_only_exists_at_the_destination() {
    let setup = Setup::new();
    let (_a, old, plan) = move_with_old_sidecar(&setup);
    let journal = Journal::new(&setup.conn);
    let run_id = journal.begin_run(&plan).expect("begin");
    let ops = journal.ops_of(run_id).expect("ops");
    let sidecar_move = ops
        .iter()
        .find(|op| op.kind == JournalKind::SidecarMove)
        .expect("sidecar move op");
    journal.mark_started(sidecar_move.id).expect("started");
    fs::rename(&old, setup.out("a.xmp")).expect("moved");
    let report = recover_interrupted(&setup.conn).expect("recover");
    assert_eq!(report.completed, 1);
}

fn run_with_real_move_hash(setup: &Setup, source: &Path, destination: &Path) -> i64 {
    let report = setup.run(&plan_of(vec![move_op(source, destination)], vec![]));
    let journal = Journal::new(&setup.conn);
    let op = journal.ops_of(report.run_id).expect("ops").remove(0);
    let (size, hash) = copy::hash_file(destination).expect("hash");
    journal.mark_done(op.id, size, &hash).expect("mark");
    report.run_id
}

#[test]
fn undo_of_a_cross_device_move_refuses_a_file_edited_since_the_move() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let moved = setup.out("a.jpg");
    let run_id = run_with_real_move_hash(&setup, &a, &moved);
    fs::write(&moved, b"alpha edited").expect("edit");
    let undo = undo_run(run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.undone, 0);
    assert_eq!(undo.problems.len(), 1);
    assert!(undo.problems[0].1.contains("modified"));
    assert_eq!(fs::read(&moved).expect("kept"), b"alpha edited");
    assert!(!a.exists());
    assert!(setup.trash.trashed.borrow().is_empty());
}

#[test]
fn undo_of_a_cross_device_move_restores_an_unmodified_file() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let moved = setup.out("a.jpg");
    let run_id = run_with_real_move_hash(&setup, &a, &moved);
    let undo = undo_run(run_id, &setup.conn, &setup.trash).expect("undo");
    assert_eq!(undo.undone, 1);
    assert_eq!(fs::read(&a).expect("restored"), b"alpha");
    assert!(!moved.exists());
}

#[cfg(unix)]
#[test]
fn copy_preserves_the_source_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    fs::set_permissions(&a, fs::Permissions::from_mode(0o640)).expect("chmod");
    let target = setup.out("a.jpg");
    copy_file(&a, &target).expect("copy");
    let mode = fs::metadata(&target).expect("meta").permissions().mode();
    assert_eq!(mode & 0o777, 0o640);
}

#[cfg(unix)]
#[test]
fn copy_of_a_read_only_source_keeps_its_time_and_mode() {
    use std::os::unix::fs::PermissionsExt;
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let past = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    fs::File::options()
        .write(true)
        .open(&a)
        .expect("open")
        .set_modified(past)
        .expect("set mtime");
    fs::set_permissions(&a, fs::Permissions::from_mode(0o400)).expect("chmod");
    let target = setup.out("a.jpg");
    copy_file(&a, &target).expect("copy");
    let meta = fs::metadata(&target).expect("meta");
    assert_eq!(meta.permissions().mode() & 0o777, 0o400);
    assert_eq!(meta.modified().expect("mtime"), past);
}

#[cfg(unix)]
#[test]
fn copy_into_a_write_only_folder_still_succeeds() {
    use std::os::unix::fs::PermissionsExt;
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let folder = setup.dir.path().join("out");
    fs::create_dir_all(&folder).expect("mkdir");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o300)).expect("chmod");
    let target = folder.join("a.jpg");
    let can_read_folder = fs::File::open(&folder).is_ok();
    let result = copy_file(&a, &target);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).expect("chmod back");
    if can_read_folder {
        return;
    }
    result.expect("copy");
    assert!(target.exists());
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod no_replace_rename {
    use std::io;
    use std::os::unix::fs::symlink;

    use rustix::io::Errno;

    use super::*;

    const FLAG_REJECTIONS: [Errno; 4] =
        [Errno::INVAL, Errno::NOSYS, Errno::NOTSUP, Errno::OPNOTSUPP];

    fn failing_with(errno: Errno) -> impl Fn(&Path, &Path) -> io::Result<()> {
        move |_, _| Err(errno.into())
    }

    #[test]
    fn the_flagged_rename_moves_the_file() {
        let setup = Setup::new();
        let a = setup.source("a.jpg", b"new");
        let target = setup.out("a.jpg");

        mv::rename_with_no_replace_flag(&a, &target).expect("rename");

        assert!(!a.exists());
        assert_eq!(fs::read(&target).expect("read"), b"new");
    }

    #[test]
    fn the_flagged_rename_leaves_an_existing_destination_alone() {
        let setup = Setup::new();
        let a = setup.source("a.jpg", b"new");
        let target = setup.out("a.jpg");
        fs::write(&target, b"old").expect("write target");

        let err = mv::rename_with_no_replace_flag(&a, &target).expect_err("refused");

        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&a).expect("read source"), b"new");
        assert_eq!(fs::read(&target).expect("read target"), b"old");
    }

    #[test]
    fn a_file_that_appears_at_the_last_moment_is_not_replaced() {
        let setup = Setup::new();
        let a = setup.source("a.jpg", b"new");
        let target = setup.out("a.jpg");
        let appear_then_rename = |from: &Path, to: &Path| {
            fs::write(to, b"late")?;
            mv::rename_with_no_replace_flag(from, to)
        };

        let result = mv::move_with(&a, &target, &setup.trash, &appear_then_rename);

        assert!(matches!(result, Err(MoveError::DestinationExists)));
        assert_eq!(fs::read(&a).expect("read source"), b"new");
        assert_eq!(fs::read(&target).expect("read target"), b"late");
    }

    #[test]
    fn a_symlink_is_renamed_as_a_link_and_never_replaces_a_dangling_one() {
        let setup = Setup::new();
        let pointee = setup.source("pointee.jpg", b"data");
        let link = setup.dir.path().join("src").join("link.jpg");
        symlink(&pointee, &link).expect("link");
        let dangling = setup.out("dangling.jpg");
        symlink(setup.out("nowhere"), &dangling).expect("dangling");

        let refused = mv::rename_with_no_replace_flag(&link, &dangling).expect_err("refused");
        mv::rename_with_no_replace_flag(&link, &setup.out("link.jpg")).expect("rename");

        assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(
            fs::read_link(&dangling).expect("dangling"),
            setup.out("nowhere")
        );
        assert_eq!(
            fs::read_link(setup.out("link.jpg")).expect("moved"),
            pointee
        );
        assert_eq!(fs::read(&pointee).expect("pointee"), b"data");
    }

    #[test]
    fn a_rejected_flag_falls_back_to_moving_without_it() {
        for errno in FLAG_REJECTIONS {
            let setup = Setup::new();
            let a = setup.source("a.jpg", b"new");
            let target = setup.out("a.jpg");

            mv::rename_exclusively(&a, &target, &failing_with(errno)).expect("fallback");

            assert!(!a.exists(), "{errno:?}");
            assert_eq!(fs::read(&target).expect("read"), b"new", "{errno:?}");
        }
    }

    #[test]
    fn the_fallback_leaves_an_existing_destination_alone() {
        for errno in FLAG_REJECTIONS {
            let setup = Setup::new();
            let a = setup.source("a.jpg", b"new");
            let target = setup.out("a.jpg");
            fs::write(&target, b"old").expect("write target");

            let err =
                mv::rename_exclusively(&a, &target, &failing_with(errno)).expect_err("refused");

            assert_eq!(err.kind(), io::ErrorKind::AlreadyExists, "{errno:?}");
            assert_eq!(fs::read(&a).expect("read source"), b"new", "{errno:?}");
            assert_eq!(fs::read(&target).expect("read target"), b"old", "{errno:?}");
        }
    }

    #[test]
    fn other_rename_errors_do_not_fall_back() {
        for errno in [Errno::EXIST, Errno::XDEV, Errno::ACCESS, Errno::PERM] {
            let setup = Setup::new();
            let a = setup.source("a.jpg", b"new");
            let target = setup.out("a.jpg");

            let err =
                mv::rename_exclusively(&a, &target, &failing_with(errno)).expect_err("propagated");

            assert_eq!(err.raw_os_error(), Some(errno.raw_os_error()));
            assert!(a.exists(), "{errno:?}");
            assert!(!target.exists(), "{errno:?}");
        }
    }

    #[test]
    fn a_cross_device_error_still_reaches_the_copy_path() {
        let setup = Setup::new();
        let a = setup.source("a.jpg", b"new");
        let target = setup.out("a.jpg");

        let outcome = mv::move_with(&a, &target, &setup.trash, &|from, to| {
            mv::rename_exclusively(from, to, &failing_with(Errno::XDEV))
        })
        .expect("move");

        assert!(outcome.across_devices);
        assert_eq!(fs::read(&target).expect("read"), b"new");
    }
}
