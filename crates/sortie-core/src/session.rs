//! The in-memory session for one open folder: its rows, decisions and unsaved changes.
//! Pure logic, no database and no UI.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::decision::{Counters, Decision};
use crate::file_entry::FileEntry;
use crate::filter::Filter;
use crate::sort::{SortKey, SortOrder, sort_by_entry};
use crate::tags::{Common, Label, Rating, TagError, TagSet, normalize_tag, tag_key};

/// Everything the user has decided about one file. The default is "nothing", which the
/// database stores as no row at all.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileState {
    /// Keep / Reject verdict.
    pub decision: Decision,
    /// Star rating.
    pub rating: Rating,
    /// Colour label.
    pub label: Label,
    /// Free-text tags.
    pub tags: TagSet,
}

impl FileState {
    /// True if every part is at its default, so the file needs no database row.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// One file in the session with its current state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The file as the scan found it.
    pub entry: FileEntry,
    /// Current verdict.
    pub decision: Decision,
    /// Current star rating.
    pub rating: Rating,
    /// Current colour label.
    pub label: Label,
    /// Current tags.
    pub tags: TagSet,
}

impl Row {
    /// A row for `entry` in the given `state`.
    pub fn new(entry: FileEntry, state: FileState) -> Self {
        Self {
            entry,
            decision: state.decision,
            rating: state.rating,
            label: state.label,
            tags: state.tags,
        }
    }

    /// A snapshot of the row's state, for saving.
    fn change(&self) -> Change {
        Change {
            path: self.entry.path.clone(),
            size: self.entry.size,
            mtime_ns: self.entry.mtime_ns(),
            state: FileState {
                decision: self.decision,
                rating: self.rating,
                label: self.label,
                tags: self.tags.clone(),
            },
        }
    }
}

/// A file's full state that has not been written to the database yet. It is a snapshot, not
/// a delta, so the writer upserts one state per file and the last one wins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Full path of the file.
    pub path: PathBuf,
    /// Size at the time of the change.
    pub size: u64,
    /// Modification time at the time of the change, in nanoseconds since 1970.
    pub mtime_ns: i64,
    /// The file's state after the change.
    pub state: FileState,
}

/// What a selection of files has in common (INF-03).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionSummary {
    /// Number of files summarised.
    pub count: usize,
    /// Their decision, if they agree.
    pub decision: Common<Decision>,
    /// Their rating, if they agree.
    pub rating: Common<Rating>,
    /// Their label, if they agree.
    pub label: Common<Label>,
    /// Tags that every file has.
    pub common_tags: Vec<String>,
    /// Tags that only some files have.
    pub partial_tags: Vec<String>,
}

/// How many rows use a tag, with the spelling shown for it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TagUse {
    name: String,
    rows: usize,
}

/// Rows of an open folder, plus the changes waiting to be saved.
#[derive(Debug)]
pub struct Session {
    root: PathBuf,
    rows: Vec<Row>,
    pending: Vec<Change>,
    /// Every tag known to the session, by case-insensitive key. Feeds autocomplete.
    tag_use: HashMap<String, TagUse>,
}

impl Session {
    /// A session for `root` holding `rows`. Nothing is pending yet.
    pub fn new(root: PathBuf, rows: Vec<Row>) -> Self {
        let mut session = Self {
            root,
            rows: Vec::new(),
            pending: Vec::new(),
            tag_use: HashMap::new(),
        };
        for row in &rows {
            for name in row.tags.iter() {
                session.note_tag(name, true);
            }
        }
        session.rows = rows;
        session
    }

    /// Adds tag names the database knows for this folder, so autocomplete can offer tags that
    /// no row in this session uses (yet).
    pub fn with_known_tags(mut self, names: impl IntoIterator<Item = String>) -> Self {
        for name in names {
            if let Ok(name) = normalize_tag(&name) {
                self.tag_use
                    .entry(tag_key(&name))
                    .or_insert(TagUse { name, rows: 0 });
            }
        }
        self
    }

    /// The folder this session belongs to.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// All rows, in their current order.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Sorts the rows in place.
    pub fn sort(&mut self, key: SortKey, order: SortOrder) {
        sort_by_entry(&mut self.rows, |row| &row.entry, key, order);
    }

    /// Sets the decision of the row at `index`. Returns false if nothing changed.
    /// A real change is queued for saving.
    pub fn set_decision(&mut self, index: usize, decision: Decision) -> bool {
        self.edit(index, |row| {
            let changed = row.decision != decision;
            row.decision = decision;
            changed
        })
    }

    /// Sets the rating of the row at `index`. Returns false if nothing changed.
    pub fn set_rating(&mut self, index: usize, rating: Rating) -> bool {
        self.edit(index, |row| {
            let changed = row.rating != rating;
            row.rating = rating;
            changed
        })
    }

    /// Sets the colour label of the row at `index`. Returns false if nothing changed.
    pub fn set_label(&mut self, index: usize, label: Label) -> bool {
        self.edit(index, |row| {
            let changed = row.label != label;
            row.label = label;
            changed
        })
    }

    /// Adds a tag to the row at `index`. Returns `Ok(false)` if the row already had it (in
    /// any case) or the index is out of range, and an error if the name is invalid.
    pub fn add_tag(&mut self, index: usize, name: &str) -> Result<bool, TagError> {
        let name = normalize_tag(name)?;
        Ok(self.add_tag_normalised(index, &name))
    }

    /// Removes a tag from the row at `index`. Returns false if the row did not have it.
    pub fn remove_tag(&mut self, index: usize, name: &str) -> bool {
        let removed = self.edit(index, |row| row.tags.remove(name));
        if removed {
            self.note_tag(name, false);
        }
        removed
    }

    /// Sets the decision of every row in `indices`. Returns how many really changed; each of
    /// those queues one change.
    pub fn set_decision_many(&mut self, indices: &[usize], decision: Decision) -> usize {
        indices
            .iter()
            .filter(|&&ix| self.set_decision(ix, decision))
            .count()
    }

    /// Sets the rating of every row in `indices`. Returns how many really changed.
    pub fn set_rating_many(&mut self, indices: &[usize], rating: Rating) -> usize {
        indices
            .iter()
            .filter(|&&ix| self.set_rating(ix, rating))
            .count()
    }

    /// Sets the label of every row in `indices`. Returns how many really changed.
    pub fn set_label_many(&mut self, indices: &[usize], label: Label) -> usize {
        indices
            .iter()
            .filter(|&&ix| self.set_label(ix, label))
            .count()
    }

    /// Adds a tag to every row in `indices`. Returns how many really changed, or an error if
    /// the name is invalid (then nothing changes). The name is checked once, up front.
    pub fn add_tag_many(&mut self, indices: &[usize], name: &str) -> Result<usize, TagError> {
        let name = normalize_tag(name)?;
        Ok(indices
            .iter()
            .filter(|&&ix| self.add_tag_normalised(ix, &name))
            .count())
    }

    /// Removes a tag from every row in `indices`. Returns how many really changed.
    pub fn remove_tag_many(&mut self, indices: &[usize], name: &str) -> usize {
        indices
            .iter()
            .filter(|&&ix| self.remove_tag(ix, name))
            .count()
    }

    /// Tag names that start with `prefix` (ignoring case and surrounding spaces), most used
    /// first, then alphabetical, at most `limit`. An empty prefix lists every tag. "Used" is the
    /// number of rows in this session that have the tag.
    pub fn tag_suggestions(&self, prefix: &str, limit: usize) -> Vec<String> {
        let prefix = tag_key(prefix.trim_start());
        let mut found: Vec<(&str, usize, String)> = self
            .tag_use
            .iter()
            .filter(|(key, _)| key.starts_with(&prefix))
            .map(|(key, used)| (used.name.as_str(), used.rows, key.clone()))
            .collect();
        found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
        found
            .into_iter()
            .take(limit)
            .map(|(name, _, _)| name.to_string())
            .collect()
    }

    /// Tags that at least one row in this session has (for the filter's tag picker), most
    /// used first, then alphabetical. Tags only known from the database are left out, since
    /// filtering by them would show nothing.
    pub fn tags_in_use(&self) -> Vec<String> {
        let mut used: Vec<(&TagUse, &String)> = self
            .tag_use
            .iter()
            .filter(|(_, tag)| tag.rows > 0)
            .map(|(key, tag)| (tag, key))
            .collect();
        used.sort_by(|a, b| b.0.rows.cmp(&a.0.rows).then_with(|| a.1.cmp(b.1)));
        used.into_iter().map(|(tag, _)| tag.name.clone()).collect()
    }

    /// What the rows at `indices` have in common. Out-of-range indices are skipped.
    pub fn summarize(&self, indices: &[usize]) -> SelectionSummary {
        let mut summary = SelectionSummary {
            count: 0,
            decision: Common::Nothing,
            rating: Common::Nothing,
            label: Common::Nothing,
            common_tags: Vec::new(),
            partial_tags: Vec::new(),
        };
        // Tag key -> (spelling, number of rows that have it).
        let mut tag_counts: HashMap<String, (&str, usize)> = HashMap::new();
        for row in indices.iter().filter_map(|&ix| self.rows.get(ix)) {
            summary.count += 1;
            summary.decision = summary.decision.merge(row.decision);
            summary.rating = summary.rating.merge(row.rating);
            summary.label = summary.label.merge(row.label);
            for name in row.tags.iter() {
                tag_counts.entry(tag_key(name)).or_insert((name, 0)).1 += 1;
            }
        }
        let mut tags: Vec<(String, &str, usize)> = tag_counts
            .into_iter()
            .map(|(key, (name, n))| (key, name, n))
            .collect();
        tags.sort();
        for (_, name, n) in tags {
            if n == summary.count {
                summary.common_tags.push(name.to_string());
            } else {
                summary.partial_tags.push(name.to_string());
            }
        }
        summary
    }

    /// Applies `edit` to the row at `index`. If it reports a change, queues a snapshot of the
    /// row's new state. Returns whether anything changed.
    fn edit(&mut self, index: usize, edit: impl FnOnce(&mut Row) -> bool) -> bool {
        let Some(row) = self.rows.get_mut(index) else {
            return false;
        };
        if !edit(row) {
            return false;
        }
        // `rows` is borrowed mutably above and `pending` is a different field, so pushing here
        // is fine: the borrow checker tracks struct fields separately inside one method.
        self.pending.push(row.change());
        true
    }

    /// Adds an already-normalised tag to one row.
    fn add_tag_normalised(&mut self, index: usize, name: &str) -> bool {
        let added = self.edit(index, |row| matches!(row.tags.insert(name), Ok(true)));
        if added {
            self.note_tag(name, true);
        }
        added
    }

    /// Records that one more (`added`) or one fewer row uses the tag.
    fn note_tag(&mut self, name: &str, added: bool) {
        let used = self.tag_use.entry(tag_key(name.trim())).or_insert(TagUse {
            name: name.trim().to_string(),
            rows: 0,
        });
        if added {
            used.rows += 1;
        } else {
            used.rows = used.rows.saturating_sub(1);
        }
    }

    /// Totals over all rows, ignoring the filter (LST-04).
    pub fn counters(&self) -> Counters {
        Counters::from_decisions(self.rows.iter().map(|row| row.decision))
    }

    /// Indices into `rows()` of the rows that pass `filter`, in order.
    pub fn visible(&self, filter: &Filter) -> Vec<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| filter.matches(row))
            .map(|(ix, _)| ix)
            .collect()
    }

    /// Removes and returns the queued changes, for the writer.
    pub fn take_pending(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.pending)
    }

    /// Puts changes back at the front of the queue after a failed write, so none are lost.
    pub fn restore_pending(&mut self, mut changes: Vec<Change>) {
        changes.append(&mut self.pending);
        self.pending = changes;
    }

    /// Number of changes waiting to be saved.
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::file_entry::FileKind;

    fn row(name: &str, size: u64, decision: Decision) -> Row {
        Row {
            entry: FileEntry {
                path: PathBuf::from("/folder").join(name),
                size,
                modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(10)),
                created: None,
                kind: FileKind::from_path(Path::new(name)),
            },
            decision,
            rating: Rating::default(),
            label: Label::None,
            tags: TagSet::new(),
        }
    }

    fn session() -> Session {
        Session::new(
            PathBuf::from("/folder"),
            vec![
                row("a.jpg", 1, Decision::Keep),
                row("b.jpg", 2, Decision::Undecided),
                row("c.raf", 3, Decision::Reject),
                row("d.jpg", 4, Decision::Undecided),
            ],
        )
    }

    #[test]
    fn counters_count_each_decision() {
        let counters = session().counters();
        assert_eq!(counters.total, 4);
        assert_eq!(counters.kept, 1);
        assert_eq!(counters.rejected, 1);
        assert_eq!(counters.undecided, 2);
    }

    #[test]
    fn setting_a_decision_queues_one_change() {
        let mut s = session();
        assert!(s.set_decision(1, Decision::Keep));
        assert!(
            !s.set_decision(1, Decision::Keep),
            "same decision is not a change"
        );
        assert!(
            !s.set_decision(99, Decision::Keep),
            "out of range is ignored"
        );

        let pending = s.take_pending();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].path, PathBuf::from("/folder/b.jpg"));
        assert_eq!(pending[0].state.decision, Decision::Keep);
        assert_eq!(pending[0].size, 2);
        assert_eq!(s.pending_len(), 0);
    }

    #[test]
    fn filter_shows_only_matching_rows() {
        let s = session();
        assert_eq!(s.visible(&Filter::default()), vec![0, 1, 2, 3]);
        let only = |d| Filter::new().with_decision(Some(d));
        assert_eq!(s.visible(&only(Decision::Keep)), vec![0]);
        assert_eq!(s.visible(&only(Decision::Reject)), vec![2]);
        assert_eq!(s.visible(&only(Decision::Undecided)), vec![1, 3]);
    }

    #[test]
    fn visible_with_combined_filters_and_empty_result() {
        let mut s = session();
        s.set_rating_many(&[0, 1, 3], Rating::new(4).expect("valid"));
        s.set_label_many(&[1, 2], Label::Red);
        s.add_tag_many(&[1, 3], "Trip").expect("valid");
        let f = Filter::new()
            .with_decision(Some(Decision::Undecided))
            .with_min_rating(Rating::new(3).expect("valid"))
            .with_tag(Some("trip".to_string()));
        assert_eq!(s.visible(&f), vec![1, 3]);
        let f = f.with_label(Some(Label::Red));
        assert_eq!(s.visible(&f), vec![1]);
        let f = f.with_decision(Some(Decision::Keep));
        assert_eq!(s.visible(&f), Vec::<usize>::new());
    }

    #[test]
    fn visible_follows_state_changes() {
        let mut s = session();
        let f = Filter::new().with_label(Some(Label::Green));
        assert!(s.visible(&f).is_empty());
        s.set_label(2, Label::Green);
        assert_eq!(s.visible(&f), vec![2]);
        s.set_label(2, Label::None);
        assert!(s.visible(&f).is_empty());
    }

    #[test]
    fn tags_in_use_lists_only_tags_with_rows() {
        let mut s = session().with_known_tags(["zeta".to_string()]);
        s.add_tag_many(&[0, 1], "Sky").expect("valid");
        assert_eq!(s.tags_in_use(), vec!["Sky"]);
        s.remove_tag_many(&[0, 1], "sky");
        assert!(s.tags_in_use().is_empty());
    }

    #[test]
    fn restore_pending_keeps_order_before_newer_changes() {
        let mut s = session();
        s.set_decision(0, Decision::Reject);
        let first = s.take_pending();
        s.set_decision(1, Decision::Keep);
        s.restore_pending(first);
        let pending = s.take_pending();
        assert_eq!(pending[0].path, PathBuf::from("/folder/a.jpg"));
        assert_eq!(pending[1].path, PathBuf::from("/folder/b.jpg"));
    }

    #[test]
    fn sort_reorders_rows_with_their_decisions() {
        let mut s = session();
        s.sort(SortKey::Size, SortOrder::Descending);
        let names: Vec<_> = s.rows().iter().map(|r| r.entry.size).collect();
        assert_eq!(names, vec![4, 3, 2, 1]);
        assert_eq!(s.rows()[1].decision, Decision::Reject);
    }

    fn stars(n: u8) -> Rating {
        Rating::new(n).expect("valid rating")
    }

    #[test]
    fn single_rating_and_label_queue_one_snapshot_each() {
        let mut s = session();
        assert!(s.set_rating(1, stars(4)));
        assert!(!s.set_rating(1, stars(4)), "same rating is a no-op");
        assert!(s.set_label(1, Label::Red));
        assert!(!s.set_label(1, Label::Red));
        assert!(!s.set_rating(99, stars(1)));
        let pending = s.take_pending();
        assert_eq!(pending.len(), 2);
        // The second snapshot carries the first change too: it is the full state.
        assert_eq!(pending[1].state.rating, stars(4));
        assert_eq!(pending[1].state.label, Label::Red);
        assert_eq!(pending[0].state.label, Label::None);
    }

    #[test]
    fn add_and_remove_tag_report_real_changes_only() {
        let mut s = session();
        assert_eq!(s.add_tag(0, "  Sky "), Ok(true));
        assert_eq!(s.add_tag(0, "sky"), Ok(false));
        assert_eq!(s.add_tag(0, "  "), Err(TagError::EmptyTag));
        assert!(!s.remove_tag(0, "water"));
        assert!(s.remove_tag(0, "SKY"));
        assert_eq!(s.take_pending().len(), 2);
        assert!(s.rows()[0].tags.is_empty());
    }

    #[test]
    fn batch_edits_queue_one_change_per_file_that_really_changed() {
        let mut s = session();
        // Row 0 is already Keep, rows 1 and 3 are not; 99 does not exist.
        assert_eq!(s.set_decision_many(&[0, 1, 3, 99], Decision::Keep), 2);
        assert_eq!(s.pending_len(), 2);
        assert_eq!(s.set_decision_many(&[0, 1, 3], Decision::Keep), 0);
        assert_eq!(s.set_rating_many(&[0, 1, 2], stars(3)), 3);
        assert_eq!(s.set_rating_many(&[0, 1, 2], stars(3)), 0);
        assert_eq!(s.set_label_many(&[2, 3], Label::Blue), 2);
        assert_eq!(s.add_tag_many(&[0, 1], "trip"), Ok(2));
        assert_eq!(s.add_tag_many(&[0, 1, 2], "Trip"), Ok(1));
        assert_eq!(s.remove_tag_many(&[0, 1, 2, 3], "TRIP"), 3);
        assert_eq!(s.pending_len(), 2 + 3 + 2 + 2 + 1 + 3);
        assert_eq!(s.add_tag_many(&[0], ""), Err(TagError::EmptyTag));
        assert_eq!(s.pending_len(), 13, "an invalid name changes nothing");
    }

    #[test]
    fn same_row_edited_twice_in_a_batch_is_not_double_counted() {
        let mut s = session();
        assert_eq!(s.set_rating_many(&[1, 1, 1], stars(2)), 1);
        assert_eq!(s.pending_len(), 1);
    }

    #[test]
    fn suggestions_match_prefix_ignoring_case_and_rank_by_use() {
        let mut s = session().with_known_tags(["Sunset".to_string(), "alpha".to_string()]);
        s.add_tag_many(&[0, 1, 2], "Sky").expect("valid");
        s.add_tag_many(&[0], "sun").expect("valid");
        s.add_tag_many(&[1], "SUNSET").expect("valid");
        // Known: Sky (3 rows), Sunset (1 row; DB spelling wins), sun (1 row), alpha (0).
        assert_eq!(s.tag_suggestions("s", 10), vec!["Sky", "sun", "Sunset"]);
        assert_eq!(s.tag_suggestions("  SU", 10), vec!["sun", "Sunset"]);
        assert_eq!(s.tag_suggestions("s", 2), vec!["Sky", "sun"]);
        assert_eq!(s.tag_suggestions("zzz", 10), Vec::<String>::new());
        assert_eq!(
            s.tag_suggestions("", 10),
            vec!["Sky", "sun", "Sunset", "alpha"]
        );
        assert_eq!(s.tag_suggestions("", 0), Vec::<String>::new());
    }

    #[test]
    fn suggestions_follow_removals() {
        let mut s = session();
        s.add_tag_many(&[0, 1], "a").expect("valid");
        s.add_tag_many(&[0], "b").expect("valid");
        s.remove_tag_many(&[0, 1], "a");
        s.add_tag_many(&[0], "b").expect("valid");
        // "b" is used once, "a" no longer; both stay known.
        assert_eq!(s.tag_suggestions("", 10), vec!["b", "a"]);
    }

    #[test]
    fn tags_in_loaded_rows_count_towards_suggestions() {
        let mut rows = vec![row("a.jpg", 1, Decision::Undecided)];
        rows[0].tags.insert("loaded").expect("valid");
        let s = Session::new(PathBuf::from("/folder"), rows);
        assert_eq!(s.tag_suggestions("lo", 5), vec!["loaded"]);
    }

    #[test]
    fn summary_reports_same_mixed_and_partial_tags() {
        let mut s = session();
        s.set_rating_many(&[0, 1], stars(2));
        s.set_label(0, Label::Green);
        s.add_tag_many(&[0, 1], "both").expect("valid");
        s.add_tag(0, "only a").expect("valid");
        let summary = s.summarize(&[0, 1, 99]);
        assert_eq!(summary.count, 2);
        assert_eq!(summary.rating, Common::Same(stars(2)));
        assert_eq!(summary.label, Common::Mixed);
        assert_eq!(summary.decision, Common::Mixed);
        assert_eq!(summary.common_tags, vec!["both"]);
        assert_eq!(summary.partial_tags, vec!["only a"]);
        assert_eq!(s.summarize(&[]).label, Common::Nothing);
    }
}
