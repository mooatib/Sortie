//! Ordering rules for the file list (SRT-01). Pure functions, unit-tested.

use std::cmp::Ordering;
use std::iter::Peekable;

use crate::file_entry::{FileEntry, FileKind};

/// The column the list is sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    /// File name, case-insensitive, numbers compared by value.
    Name,
    /// Modification time. Files without a time sort first.
    Modified,
    /// Size in bytes.
    Size,
    /// File category, then extension.
    Type,
}

/// Direction of the sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    /// Smallest or earliest first.
    Ascending,
    /// Largest or latest first.
    Descending,
}

impl SortOrder {
    /// The opposite direction.
    pub fn flipped(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }
}

/// Sorts `entries` in place. The sort is stable, and ties fall back to the full path so the
/// result is the same on every run.
pub fn sort_entries(entries: &mut [FileEntry], key: SortKey, order: SortOrder) {
    sort_by_entry(entries, |entry| entry, key, order);
}

/// Sorts any items that carry a `FileEntry`, such as list rows, using the same rules.
pub fn sort_by_entry<T>(
    items: &mut [T],
    entry_of: impl Fn(&T) -> &FileEntry,
    key: SortKey,
    order: SortOrder,
) {
    items.sort_by(|a, b| {
        let (a, b) = (entry_of(a), entry_of(b));
        let primary = compare_by_key(a, b, key);
        let ordered = match order {
            SortOrder::Ascending => primary,
            SortOrder::Descending => primary.reverse(),
        };
        // Tie-break on the path, always ascending, so equal keys do not shuffle.
        ordered.then_with(|| a.path.cmp(&b.path))
    });
}

fn compare_by_key(a: &FileEntry, b: &FileEntry, key: SortKey) -> Ordering {
    match key {
        SortKey::Name => natural_cmp(&a.name_lossy(), &b.name_lossy()),
        SortKey::Modified => a.modified.cmp(&b.modified),
        SortKey::Size => a.size.cmp(&b.size),
        SortKey::Type => kind_rank(a.kind)
            .cmp(&kind_rank(b.kind))
            .then_with(|| a.extension_lossy().cmp(&b.extension_lossy())),
    }
}

fn kind_rank(kind: FileKind) -> u8 {
    match kind {
        FileKind::Image => 0,
        FileKind::Raw => 1,
        FileKind::Video => 2,
        FileKind::Other => 3,
    }
}

/// Compares two names case-insensitively, treating runs of digits as numbers.
/// So "IMG_2" sorts before "IMG_10".
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut left = a.chars().flat_map(char::to_lowercase).peekable();
    let mut right = b.chars().flat_map(char::to_lowercase).peekable();
    loop {
        match (left.peek().copied(), right.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let left_digits = take_digits(&mut left);
                let right_digits = take_digits(&mut right);
                // Compare by value: strip leading zeros, then length, then digits.
                let l = left_digits.trim_start_matches('0');
                let r = right_digits.trim_start_matches('0');
                match l.len().cmp(&r.len()).then_with(|| l.cmp(r)) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
            (Some(x), Some(y)) => {
                match x.cmp(&y) {
                    Ordering::Equal => {}
                    other => return other,
                }
                left.next();
                right.next();
            }
        }
    }
}

/// Reads a run of ASCII digits from the iterator.
fn take_digits<I: Iterator<Item = char>>(chars: &mut Peekable<I>) -> String {
    let mut digits = String::new();
    while let Some(c) = chars.peek().copied() {
        if !c.is_ascii_digit() {
            break;
        }
        digits.push(c);
        chars.next();
    }
    digits
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    use super::*;

    fn entry(name: &str, size: u64, modified_secs: Option<u64>) -> FileEntry {
        let path = PathBuf::from(name);
        FileEntry {
            kind: FileKind::from_path(&path),
            path,
            size,
            modified: modified_secs.map(|s| SystemTime::UNIX_EPOCH + Duration::from_secs(s)),
            created: None,
        }
    }

    fn names(entries: &[FileEntry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| e.name_lossy().into_owned())
            .collect()
    }

    #[test]
    fn natural_order_compares_numbers_by_value() {
        assert_eq!(natural_cmp("IMG_2", "IMG_10"), Ordering::Less);
        assert_eq!(natural_cmp("IMG_010", "IMG_9"), Ordering::Greater);
        assert_eq!(natural_cmp("a1", "a01"), Ordering::Equal);
        assert_eq!(natural_cmp("abc", "abcd"), Ordering::Less);
    }

    #[test]
    fn name_sort_is_case_insensitive() {
        let mut v = vec![
            entry("b.jpg", 1, None),
            entry("A.jpg", 1, None),
            entry("c.jpg", 1, None),
        ];
        sort_entries(&mut v, SortKey::Name, SortOrder::Ascending);
        assert_eq!(names(&v), vec!["A.jpg", "b.jpg", "c.jpg"]);
    }

    #[test]
    fn name_sort_descending_reverses() {
        let mut v = vec![entry("IMG_2.jpg", 1, None), entry("IMG_10.jpg", 1, None)];
        sort_entries(&mut v, SortKey::Name, SortOrder::Descending);
        assert_eq!(names(&v), vec!["IMG_10.jpg", "IMG_2.jpg"]);
    }

    #[test]
    fn size_sort_both_directions() {
        let mut v = vec![
            entry("a", 30, None),
            entry("b", 10, None),
            entry("c", 20, None),
        ];
        sort_entries(&mut v, SortKey::Size, SortOrder::Ascending);
        assert_eq!(names(&v), vec!["b", "c", "a"]);
        sort_entries(&mut v, SortKey::Size, SortOrder::Descending);
        assert_eq!(names(&v), vec!["a", "c", "b"]);
    }

    #[test]
    fn modified_sort_puts_unknown_times_first_when_ascending() {
        let mut v = vec![
            entry("new", 1, Some(200)),
            entry("none", 1, None),
            entry("old", 1, Some(100)),
        ];
        sort_entries(&mut v, SortKey::Modified, SortOrder::Ascending);
        assert_eq!(names(&v), vec!["none", "old", "new"]);
    }

    #[test]
    fn type_sort_groups_by_kind_then_extension() {
        let mut v = vec![
            entry("movie.mp4", 1, None),
            entry("notes.txt", 1, None),
            entry("photo.jpg", 1, None),
            entry("shot.raf", 1, None),
            entry("art.png", 1, None),
        ];
        sort_entries(&mut v, SortKey::Type, SortOrder::Ascending);
        assert_eq!(
            names(&v),
            vec!["photo.jpg", "art.png", "shot.raf", "movie.mp4", "notes.txt"]
        );
    }

    #[test]
    fn equal_keys_fall_back_to_path_and_stay_stable() {
        let mut v = vec![
            entry("z.jpg", 5, None),
            entry("a.jpg", 5, None),
            entry("m.jpg", 5, None),
        ];
        sort_entries(&mut v, SortKey::Size, SortOrder::Ascending);
        assert_eq!(names(&v), vec!["a.jpg", "m.jpg", "z.jpg"]);
        // Same result when the input is already sorted: no shuffling between runs.
        sort_entries(&mut v, SortKey::Size, SortOrder::Ascending);
        assert_eq!(names(&v), vec!["a.jpg", "m.jpg", "z.jpg"]);
    }

    #[test]
    fn file_kind_is_case_insensitive() {
        assert_eq!(FileKind::from_path(Path::new("X.RAF")), FileKind::Raw);
        assert_eq!(FileKind::from_path(Path::new("x.JpG")), FileKind::Image);
        assert_eq!(FileKind::from_path(Path::new("noext")), FileKind::Other);
    }
}
