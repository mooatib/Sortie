//! Matches stored file states to a fresh scan, and re-links files that were moved.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::DbError;
use super::path_codec::encode_path;
use super::store::{StoredRow, folder_id, load_rows, load_tag_names, relocate};
use crate::file_entry::FileEntry;
use crate::hash::{QuickHash, quick_hash};
use crate::session::{FileState, Row};

/// A stored row whose file has a new location, to be written back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relink {
    /// The stored row to update.
    pub row_id: i64,
    /// Its new path relative to the folder root.
    pub rel_path: PathBuf,
    /// The file's current size.
    pub size: u64,
    /// The file's current modification time.
    pub mtime_ns: i64,
}

/// Result of matching stored rows to scanned entries.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Matching {
    /// One state per entry, in the same order as the entries.
    pub states: Vec<FileState>,
    /// Rows to update because their file moved.
    pub relinks: Vec<Relink>,
}

/// Matches entries to stored rows. Two passes:
///
/// 1. Identity: same relative path, size and modification time.
/// 2. Content: an unmatched file whose quick fingerprint equals an unmatched row's. This
///    re-links files that were renamed or moved. `hash_of` is only called for unmatched
///    files, and only while unmatched rows with a fingerprint remain.
///
/// Rows that match nothing are left alone: the file may be on a disconnected drive.
pub fn match_rows(
    entries: &[FileEntry],
    root: &Path,
    stored: &[StoredRow],
    hash_of: impl Fn(&Path) -> Option<QuickHash>,
) -> Matching {
    let mut states = vec![FileState::default(); entries.len()];
    let mut matched = vec![false; entries.len()];
    let mut used = vec![false; stored.len()];
    let mut relinks = Vec::new();

    let mut by_identity: HashMap<(Vec<u8>, u64, i64), usize> = HashMap::new();
    for (ix, row) in stored.iter().enumerate() {
        by_identity.insert((encode_path(&row.rel_path), row.size, row.mtime_ns), ix);
    }
    for (ix, entry) in entries.iter().enumerate() {
        let rel = relative(&entry.path, root);
        let key = (encode_path(rel), entry.size, entry.mtime_ns());
        if let Some(&row_ix) = by_identity.get(&key) {
            // `stored` is only borrowed, so the state (with its tags) has to be cloned out.
            states[ix] = stored[row_ix].state.clone();
            matched[ix] = true;
            used[row_ix] = true;
        }
    }

    // Paths still held by stored rows that matched nothing, for example a file that was
    // overwritten in place. A relink onto such a path would break the unique path rule.
    let occupied: HashSet<Vec<u8>> = stored
        .iter()
        .enumerate()
        .filter(|(row_ix, _)| !used[*row_ix])
        .map(|(_, row)| encode_path(&row.rel_path))
        .collect();

    let mut by_hash: HashMap<QuickHash, Vec<usize>> = HashMap::new();
    for (row_ix, row) in stored.iter().enumerate() {
        if let (false, Some(hash)) = (used[row_ix], row.quick_hash) {
            by_hash.entry(hash).or_default().push(row_ix);
        }
    }
    for (ix, entry) in entries.iter().enumerate() {
        if matched[ix] || by_hash.is_empty() {
            continue;
        }
        if occupied.contains(&encode_path(relative(&entry.path, root))) {
            continue;
        }
        let Some(hash) = hash_of(&entry.path) else {
            continue;
        };
        let Some(candidates) = by_hash.get_mut(&hash) else {
            continue;
        };
        let Some(row_ix) = candidates.pop() else {
            continue;
        };
        states[ix] = stored[row_ix].state.clone();
        used[row_ix] = true;
        matched[ix] = true;
        relinks.push(Relink {
            row_id: stored[row_ix].id,
            rel_path: relative(&entry.path, root).to_path_buf(),
            size: entry.size,
            mtime_ns: entry.mtime_ns(),
        });
    }

    Matching { states, relinks }
}

/// Reads the folder's stored states, re-links moved files, and returns one state per
/// entry. Relinks are written in one transaction. The entries are only borrowed, so a
/// database error never costs the caller its scan.
pub fn load_matching(
    conn: &mut Connection,
    root: &Path,
    entries: &[FileEntry],
) -> Result<Matching, DbError> {
    let tx = conn.transaction()?;
    let folder = folder_id(&tx, root)?;
    let stored = load_rows(&tx, folder)?;
    let matching = match_rows(entries, root, &stored, |path| quick_hash(path).ok());
    for link in &matching.relinks {
        relocate(&tx, link.row_id, &link.rel_path, link.size, link.mtime_ns)?;
    }
    tx.commit()?;
    Ok(matching)
}

/// What the database knows about a folder's files.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    /// One state per entry, in the same order as the entries.
    pub states: Vec<FileState>,
    /// Every tag name used by files of the folder, for autocomplete.
    pub known_tags: Vec<String>,
}

/// States for `entries`, read from the database at `db_path`. With no path, persistence is off
/// and everything is default. On a database error, everything is default and the error is
/// returned so the caller can tell the user.
pub fn states_for(
    db_path: Option<&Path>,
    root: &Path,
    entries: &[FileEntry],
) -> (Loaded, Option<DbError>) {
    let empty = || Loaded {
        states: vec![FileState::default(); entries.len()],
        known_tags: Vec::new(),
    };
    let Some(db_path) = db_path else {
        return (empty(), None);
    };
    let loaded = super::open(db_path).and_then(|mut conn| {
        let matching = load_matching(&mut conn, root, entries)?;
        let folder = folder_id(&conn, root)?;
        Ok(Loaded {
            states: matching.states,
            known_tags: load_tag_names(&conn, folder)?,
        })
    });
    match loaded {
        Ok(loaded) => (loaded, None),
        Err(err) => (empty(), Some(err)),
    }
}

/// Pairs scanned entries with their states. Both must be in the same order.
pub fn pair_rows(entries: Vec<FileEntry>, states: Vec<FileState>) -> Vec<Row> {
    entries
        .into_iter()
        .zip(states)
        .map(|(entry, state)| Row::new(entry, state))
        .collect()
}

/// The path relative to `root`. Falls back to the whole path if it is not under `root`.
fn relative<'a>(path: &'a Path, root: &Path) -> &'a Path {
    path.strip_prefix(root).unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::db::writer::write_changes;
    use crate::decision::Decision;
    use crate::file_entry::FileKind;
    use crate::session::Change;
    use crate::tags::{Label, Rating};

    fn decisions_of(matching: &Matching) -> Vec<Decision> {
        matching.states.iter().map(|state| state.decision).collect()
    }

    fn entry(root: &Path, name: &str, size: u64, secs: u64) -> FileEntry {
        FileEntry {
            path: root.join(name),
            size,
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs)),
            created: None,
            kind: FileKind::from_path(Path::new(name)),
        }
    }

    fn stored(
        id: i64,
        name: &str,
        size: u64,
        secs: u64,
        hash: Option<QuickHash>,
        decision: Decision,
    ) -> StoredRow {
        StoredRow {
            id,
            rel_path: PathBuf::from(name),
            size,
            mtime_ns: entry(Path::new(""), name, size, secs).mtime_ns(),
            quick_hash: hash,
            state: FileState {
                decision,
                ..FileState::default()
            },
        }
    }

    #[test]
    fn identity_match_needs_path_size_and_time() {
        let root = Path::new("/r");
        let rows = [stored(1, "a.jpg", 5, 100, None, Decision::Keep)];
        let same = [entry(root, "a.jpg", 5, 100)];
        let changed_time = [entry(root, "a.jpg", 5, 101)];

        let hit = match_rows(&same, root, &rows, |_| None);
        assert_eq!(decisions_of(&hit), vec![Decision::Keep]);
        assert!(hit.relinks.is_empty());

        let miss = match_rows(&changed_time, root, &rows, |_| None);
        assert_eq!(decisions_of(&miss), vec![Decision::Undecided]);
    }

    #[test]
    fn renamed_file_is_relinked_by_fingerprint() {
        let root = Path::new("/r");
        let hash = [3u8; 32];
        let rows = [stored(7, "old.raf", 9, 50, Some(hash), Decision::Reject)];
        let scanned = [entry(root, "new.raf", 9, 50)];

        let result = match_rows(&scanned, root, &rows, |_| Some(hash));

        assert_eq!(decisions_of(&result), vec![Decision::Reject]);
        assert_eq!(
            result.relinks,
            vec![Relink {
                row_id: 7,
                rel_path: PathBuf::from("new.raf"),
                size: 9,
                mtime_ns: entry(root, "new.raf", 9, 50).mtime_ns(),
            }]
        );
    }

    #[test]
    fn relink_onto_a_path_held_by_a_stale_row_is_skipped() {
        let root = Path::new("/r");
        let hash = [4u8; 32];
        // b.jpg was overwritten in place, so its stored row no longer matches the file on disk.
        let rows = [
            stored(1, "a.jpg", 5, 100, Some(hash), Decision::Keep),
            stored(2, "b.jpg", 6, 200, None, Decision::Keep),
        ];
        // a.jpg was renamed to b.jpg: its fingerprint matches row 1, but b.jpg is taken.
        let scanned = [entry(root, "b.jpg", 5, 300)];

        let result = match_rows(&scanned, root, &rows, |_| Some(hash));

        assert_eq!(decisions_of(&result), vec![Decision::Undecided]);
        assert!(result.relinks.is_empty());
    }

    #[test]
    fn hash_is_not_computed_when_nothing_is_left_to_match() {
        let root = Path::new("/r");
        let rows = [stored(1, "a.jpg", 5, 100, None, Decision::Keep)];
        let scanned = [entry(root, "a.jpg", 5, 100)];
        let result = match_rows(&scanned, root, &rows, |_| panic!("should not hash"));
        assert_eq!(decisions_of(&result), vec![Decision::Keep]);
    }

    #[test]
    fn decisions_survive_reopen_and_rename_on_disk() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        let db_path = dir.path().join("db").join("sortie.db");
        let original = root.join("IMG_1.RAF");
        std::fs::write(&original, vec![42u8; 300_000]).expect("write");

        {
            let mut conn = crate::db::open(&db_path).expect("open");
            let meta = std::fs::metadata(&original).expect("stat");
            let scanned = vec![FileEntry::from_metadata(original.clone(), &meta)];
            let matching = load_matching(&mut conn, root, &scanned).expect("load");
            assert_eq!(decisions_of(&matching), vec![Decision::Undecided]);
            write_changes(
                &mut conn,
                root,
                &[Change {
                    path: original.clone(),
                    size: meta.len(),
                    mtime_ns: scanned_mtime(&original),
                    state: FileState {
                        decision: Decision::Keep,
                        ..FileState::default()
                    },
                }],
            )
            .expect("write");
        }

        // Rename outside the app, then reopen: the decision follows the file.
        let renamed = root.join("IMG_1_moved.RAF");
        std::fs::rename(&original, &renamed).expect("rename");
        let mut conn = crate::db::open(&db_path).expect("reopen");
        let meta = std::fs::metadata(&renamed).expect("stat");
        let scanned = vec![FileEntry::from_metadata(renamed.clone(), &meta)];
        let matching = load_matching(&mut conn, root, &scanned).expect("load");
        assert_eq!(decisions_of(&matching), vec![Decision::Keep]);
        assert_eq!(matching.relinks.len(), 1);

        // The row now points at the new name, so a second load matches by identity.
        let meta = std::fs::metadata(&renamed).expect("stat");
        let again = load_matching(&mut conn, root, &[FileEntry::from_metadata(renamed, &meta)])
            .expect("load again");
        assert_eq!(decisions_of(&again), vec![Decision::Keep]);
        assert!(again.relinks.is_empty());
    }

    fn scanned_mtime(path: &Path) -> i64 {
        let meta = std::fs::metadata(path).expect("stat");
        FileEntry::from_metadata(path.to_path_buf(), &meta).mtime_ns()
    }

    #[test]
    fn rating_label_and_tags_follow_a_moved_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        let db_path = root.join("db").join("sortie.db");
        let original = root.join("IMG_2.RAF");
        std::fs::write(&original, vec![7u8; 300_000]).expect("write");
        let mut wanted = FileState {
            rating: Rating::new(5).expect("valid"),
            label: Label::Green,
            ..FileState::default()
        };
        wanted.tags.insert("Trip").expect("valid");
        wanted.tags.insert("sea").expect("valid");

        let mut conn = crate::db::open(&db_path).expect("open");
        write_changes(
            &mut conn,
            root,
            &[Change {
                path: original.clone(),
                size: 300_000,
                mtime_ns: 0,
                state: wanted.clone(),
            }],
        )
        .expect("write");

        let renamed = root.join("sub_moved.RAF");
        std::fs::rename(&original, &renamed).expect("rename");
        let meta = std::fs::metadata(&renamed).expect("stat");
        let scanned = [FileEntry::from_metadata(renamed, &meta)];
        let (loaded, error) = states_for(Some(&db_path), root, &scanned);
        assert!(error.is_none());
        assert_eq!(loaded.states, vec![wanted]);
        assert_eq!(loaded.known_tags, vec!["sea", "Trip"]);
    }

    #[test]
    fn states_for_without_a_database_is_all_default() {
        let root = Path::new("/r");
        let entries = [entry(root, "a.jpg", 1, 1), entry(root, "b.jpg", 1, 1)];
        let (loaded, error) = states_for(None, root, &entries);
        assert!(error.is_none());
        assert_eq!(loaded.states, vec![FileState::default(); 2]);
        assert!(loaded.known_tags.is_empty());
    }
}
