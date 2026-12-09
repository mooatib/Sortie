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

    fn run(&self, plan: &OperationPlan) -> RunReport {
        execute(plan, &self.conn, &CancelFlag::new(), &mut |_| {}).expect("execute")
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
        skipped: Vec::new(),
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
    let report = execute(&plan, &setup.conn, &CancelFlag::new(), &mut |p| {
        seen.push(p)
    })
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
    let report = execute(&plan, &setup.conn, &cancel, &mut |p| {
        if p.finished == 2 {
            flag.cancel();
        }
    })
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

#[cfg(unix)]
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

#[test]
fn a_plan_with_a_move_is_refused_before_anything_is_written() {
    let setup = Setup::new();
    let a = setup.source("a.jpg", b"alpha");
    let mut op = copy_op(&a, &setup.out("a.jpg"));
    op.kind = OpKind::Move;
    let plan = plan_of(vec![op], vec![]);
    let result = execute(&plan, &setup.conn, &CancelFlag::new(), &mut |_| {});
    assert!(matches!(result, Err(RunError::MoveNotSupported)));
    let runs: i64 = setup
        .conn
        .query_row("SELECT COUNT(*) FROM runs", [], |r| r.get(0))
        .expect("count");
    assert_eq!(runs, 0);
    assert!(a.exists());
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
        failed: Vec::new(),
        cancelled: false,
    };
    run::copy_one(&journal, &ops[0], &mut report).expect("copy_one");
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].0, setup.out("a.jpg"));
}
