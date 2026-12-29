use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::decision::{Counters, Decision};
use crate::file_entry::FileEntry;
use crate::filter::Filter;
use crate::history::{MarkHistory, PreviousMark};
use crate::sort::{SortKey, SortOrder, sort_by_entry};
use crate::tags::{Common, Label, Rating, TagError, TagSet, normalize_tag, tag_key};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileState {
    pub decision: Decision,
    pub rating: Rating,
    pub label: Label,
    pub tags: TagSet,
}

impl FileState {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub entry: FileEntry,
    pub decision: Decision,
    pub rating: Rating,
    pub label: Label,
    pub tags: TagSet,
}

impl Row {
    pub fn new(entry: FileEntry, state: FileState) -> Self {
        Self {
            entry,
            decision: state.decision,
            rating: state.rating,
            label: state.label,
            tags: state.tags,
        }
    }

    fn state(&self) -> FileState {
        FileState {
            decision: self.decision,
            rating: self.rating,
            label: self.label,
            tags: self.tags.clone(),
        }
    }

    fn mark(&self) -> PreviousMark {
        PreviousMark {
            path: self.entry.path.clone(),
            size: self.entry.size,
            mtime_ns: self.entry.mtime_ns(),
            state: self.state(),
        }
    }

    fn change(&self) -> Change {
        Change {
            path: self.entry.path.clone(),
            size: self.entry.size,
            mtime_ns: self.entry.mtime_ns(),
            state: self.state(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub path: PathBuf,
    pub size: u64,
    pub mtime_ns: i64,
    pub state: FileState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionSummary {
    pub count: usize,
    pub decision: Common<Decision>,
    pub rating: Common<Rating>,
    pub label: Common<Label>,
    pub common_tags: Vec<String>,
    pub partial_tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TagUse {
    name: String,
    rows: usize,
}

#[derive(Debug)]
pub struct Session {
    root: PathBuf,
    rows: Vec<Row>,
    pending: Vec<Change>,
    tag_use: HashMap<String, TagUse>,
    history: MarkHistory,
}

impl Session {
    pub fn new(root: PathBuf, rows: Vec<Row>) -> Self {
        let mut session = Self {
            root,
            rows: Vec::new(),
            pending: Vec::new(),
            tag_use: HashMap::new(),
            history: MarkHistory::default(),
        };
        for row in &rows {
            for name in row.tags.iter() {
                session.note_tag(name, true);
            }
        }
        session.rows = rows;
        session
    }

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

    pub fn inherit_history(&mut self, previous: &mut Session) {
        if previous.root == self.root {
            self.history = std::mem::take(&mut previous.history);
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn sort(&mut self, key: SortKey, order: SortOrder) {
        sort_by_entry(&mut self.rows, |row| &row.entry, key, order);
    }

    pub fn apply_order(&mut self, order: &[usize]) -> bool {
        if order.len() != self.rows.len() {
            return false;
        }
        let mut seen = vec![false; order.len()];
        for &ix in order {
            match seen.get_mut(ix) {
                Some(slot) if !*slot => *slot = true,
                _ => return false,
            }
        }
        let mut slots: Vec<Option<Row>> = std::mem::take(&mut self.rows)
            .into_iter()
            .map(Some)
            .collect();
        self.rows = order.iter().filter_map(|&ix| slots[ix].take()).collect();
        true
    }

    pub fn set_decision(&mut self, index: usize, decision: Decision) -> bool {
        self.edit(index, |row| {
            let changed = row.decision != decision;
            row.decision = decision;
            changed
        })
    }

    pub fn set_rating(&mut self, index: usize, rating: Rating) -> bool {
        self.edit(index, |row| {
            let changed = row.rating != rating;
            row.rating = rating;
            changed
        })
    }

    pub fn set_label(&mut self, index: usize, label: Label) -> bool {
        self.edit(index, |row| {
            let changed = row.label != label;
            row.label = label;
            changed
        })
    }

    pub fn add_tag(&mut self, index: usize, name: &str) -> Result<bool, TagError> {
        let name = normalize_tag(name)?;
        Ok(self.add_tag_normalised(index, &name))
    }

    pub fn remove_tag(&mut self, index: usize, name: &str) -> bool {
        let removed = self.edit(index, |row| row.tags.remove(name));
        if removed {
            self.note_tag(name, false);
        }
        removed
    }

    pub fn set_decision_many(&mut self, indices: &[usize], decision: Decision) -> usize {
        self.edit_many(indices, |session, ix| session.set_decision(ix, decision))
    }

    pub fn set_rating_many(&mut self, indices: &[usize], rating: Rating) -> usize {
        self.edit_many(indices, |session, ix| session.set_rating(ix, rating))
    }

    pub fn rate_many(&mut self, indices: &[usize], rating: Rating) -> usize {
        self.edit_many(indices, |session, ix| session.rate(ix, rating))
    }

    fn rate(&mut self, index: usize, rating: Rating) -> bool {
        self.edit(index, |row| {
            let keeps = rating > Rating::default() && row.decision == Decision::Undecided;
            let changed = keeps || row.rating != rating;
            row.rating = rating;
            if keeps {
                row.decision = Decision::Keep;
            }
            changed
        })
    }

    pub fn set_label_many(&mut self, indices: &[usize], label: Label) -> usize {
        self.edit_many(indices, |session, ix| session.set_label(ix, label))
    }

    pub fn add_tag_many(&mut self, indices: &[usize], name: &str) -> Result<usize, TagError> {
        let name = normalize_tag(name)?;
        Ok(self.edit_many(indices, |session, ix| session.add_tag_normalised(ix, &name)))
    }

    pub fn remove_tag_many(&mut self, indices: &[usize], name: &str) -> usize {
        self.edit_many(indices, |session, ix| session.remove_tag(ix, name))
    }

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

    pub fn summarize(&self, indices: &[usize]) -> SelectionSummary {
        let mut summary = SelectionSummary {
            count: 0,
            decision: Common::Nothing,
            rating: Common::Nothing,
            label: Common::Nothing,
            common_tags: Vec::new(),
            partial_tags: Vec::new(),
        };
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

    pub fn undo_last_edit(&mut self) -> Vec<usize> {
        let rows: HashMap<&Path, (usize, &Row)> = self
            .rows
            .iter()
            .enumerate()
            .map(|(ix, row)| (row.entry.path.as_path(), (ix, row)))
            .collect();
        let find = |mark: &PreviousMark| {
            let &(ix, row) = rows.get(mark.path.as_path())?;
            let same_file = row.entry.size == mark.size && row.entry.mtime_ns() == mark.mtime_ns;
            same_file.then_some(ix)
        };
        let Some(step) = self.history.take_latest(|mark| find(mark).is_some()) else {
            return Vec::new();
        };
        let mut restored: Vec<(usize, FileState)> = step
            .into_iter()
            .filter_map(|mark| Some((find(&mark)?, mark.state)))
            .collect();
        restored.sort_by_key(|&(ix, _)| ix);
        restored
            .into_iter()
            .map(|(ix, state)| {
                self.restore_state(ix, state);
                ix
            })
            .collect()
    }

    fn restore_state(&mut self, index: usize, state: FileState) {
        let Some(row) = self.rows.get_mut(index) else {
            return;
        };
        row.decision = state.decision;
        row.rating = state.rating;
        row.label = state.label;
        let replaced = std::mem::replace(&mut row.tags, state.tags.clone());
        self.pending.push(row.change());
        for name in replaced.iter() {
            self.note_tag(name, false);
        }
        for name in state.tags.iter() {
            self.note_tag(name, true);
        }
    }

    fn edit_many(
        &mut self,
        indices: &[usize],
        mut edit: impl FnMut(&mut Self, usize) -> bool,
    ) -> usize {
        let mut step = Vec::new();
        for &ix in indices {
            let Some(row) = self.rows.get(ix) else {
                continue;
            };
            let previous = row.mark();
            if edit(self, ix) {
                step.push(previous);
            }
        }
        let changed = step.len();
        self.history.record(step);
        changed
    }

    fn edit(&mut self, index: usize, edit: impl FnOnce(&mut Row) -> bool) -> bool {
        let Some(row) = self.rows.get_mut(index) else {
            return false;
        };
        if !edit(row) {
            return false;
        }
        self.pending.push(row.change());
        true
    }

    fn add_tag_normalised(&mut self, index: usize, name: &str) -> bool {
        let added = self.edit(index, |row| matches!(row.tags.insert(name), Ok(true)));
        if added {
            self.note_tag(name, true);
        }
        added
    }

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

    pub fn counters(&self) -> Counters {
        Counters::from_decisions(self.rows.iter().map(|row| row.decision))
    }

    pub fn visible(&self, filter: &Filter) -> Vec<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| filter.matches(row))
            .map(|(ix, _)| ix)
            .collect()
    }

    pub fn take_pending(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.pending)
    }

    pub fn restore_pending(&mut self, mut changes: Vec<Change>) {
        changes.append(&mut self.pending);
        self.pending = changes;
    }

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
    fn undo_restores_one_whole_step_at_a_time() {
        let mut s = session();
        let rating = Rating::new(4).expect("valid rating");
        s.rate_many(&[1, 2, 3], rating);
        s.set_label_many(&[1], Label::Red);
        assert_eq!(s.undo_last_edit(), vec![1]);
        assert_eq!(s.rows()[1].label, Label::None);
        assert_eq!(s.rows()[1].rating, rating);
        assert_eq!(s.undo_last_edit(), vec![1, 2, 3]);
        assert_eq!(s.rows()[1].decision, Decision::Undecided);
        assert_eq!(s.rows()[2].decision, Decision::Reject);
        assert_eq!(s.rows()[1].rating, Rating::default());
        assert!(s.undo_last_edit().is_empty());
    }

    #[test]
    fn undo_only_covers_files_that_changed() {
        let mut s = session();
        s.set_decision_many(&[0, 1], Decision::Keep);
        assert_eq!(s.undo_last_edit(), vec![1]);
        s.set_decision_many(&[0], Decision::Keep);
        assert!(s.undo_last_edit().is_empty());
    }

    #[test]
    fn undo_finds_the_file_after_a_sort() {
        let mut s = session();
        s.set_decision_many(&[1], Decision::Reject);
        assert!(s.apply_order(&[3, 2, 1, 0]));
        assert_eq!(s.undo_last_edit(), vec![2]);
        assert_eq!(s.rows()[2].entry.name_lossy(), "b.jpg");
        assert_eq!(s.rows()[2].decision, Decision::Undecided);
    }

    #[test]
    fn undo_queues_the_restored_state_for_saving() {
        let mut s = session();
        s.set_decision_many(&[1], Decision::Keep);
        s.take_pending();
        s.undo_last_edit();
        let pending = s.take_pending();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].path, PathBuf::from("/folder/b.jpg"));
        assert_eq!(pending[0].state, FileState::default());
    }

    #[test]
    fn undo_restores_tags_and_their_use_counts() {
        let mut s = session();
        s.add_tag_many(&[0, 1], "beach").expect("valid tag");
        s.remove_tag_many(&[0, 1], "beach");
        assert!(s.tags_in_use().is_empty());
        s.undo_last_edit();
        assert_eq!(s.tags_in_use(), vec!["beach"]);
        assert!(s.rows()[1].tags.contains("beach"));
        s.undo_last_edit();
        assert!(s.tags_in_use().is_empty());
        assert!(!s.rows()[1].tags.contains("beach"));
    }

    fn session_at(root: &str) -> Session {
        Session::new(PathBuf::from(root), session().rows().to_vec())
    }

    #[test]
    fn history_survives_a_rescan_of_the_same_folder() {
        let mut s = session();
        s.set_decision_many(&[1], Decision::Keep);
        let mut empty = Session::new(PathBuf::from("/folder"), Vec::new());
        empty.inherit_history(&mut s);
        assert!(empty.undo_last_edit().is_empty());
        let mut rescanned = Session::new(PathBuf::from("/folder"), s.rows().to_vec());
        rescanned.inherit_history(&mut empty);
        assert_eq!(rescanned.undo_last_edit(), vec![1]);
        assert_eq!(rescanned.rows()[1].decision, Decision::Undecided);
    }

    #[test]
    fn history_is_dropped_for_another_folder() {
        let mut s = session();
        s.set_decision_many(&[1], Decision::Keep);
        let mut other = session_at("/other");
        other.inherit_history(&mut s);
        assert!(other.undo_last_edit().is_empty());
    }

    #[test]
    fn undo_leaves_a_replaced_file_alone() {
        let mut s = session();
        s.set_decision_many(&[1], Decision::Keep);
        let mut rows = s.rows().to_vec();
        rows[1].entry.size += 1;
        let mut rescanned = Session::new(PathBuf::from("/folder"), rows);
        rescanned.inherit_history(&mut s);
        assert!(rescanned.undo_last_edit().is_empty());
        assert_eq!(rescanned.rows()[1].decision, Decision::Keep);
        assert_eq!(rescanned.pending_len(), 0);
    }

    #[test]
    fn apply_order_permutes_rows_and_keeps_their_state() {
        let mut s = session();
        assert!(s.apply_order(&[3, 2, 1, 0]));
        let names: Vec<String> = s
            .rows()
            .iter()
            .map(|r| r.entry.name_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["d.jpg", "c.raf", "b.jpg", "a.jpg"]);
        assert_eq!(s.rows()[1].decision, Decision::Reject);
        assert_eq!(s.rows()[3].decision, Decision::Keep);
    }

    #[test]
    fn apply_order_rejects_invalid_orders() {
        let mut s = session();
        assert!(!s.apply_order(&[0, 1, 2]));
        assert!(!s.apply_order(&[0, 1, 2, 2]));
        assert!(!s.apply_order(&[0, 1, 2, 4]));
        assert_eq!(s.rows()[0].entry.name_lossy(), "a.jpg");
        assert_eq!(s.rows().len(), 4);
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
    fn rating_keeps_undecided_files_and_leaves_other_decisions() {
        let mut s = session();
        assert_eq!(s.rate_many(&[0, 1, 2], stars(4)), 3);
        assert_eq!(s.rows()[0].decision, Decision::Keep);
        assert_eq!(s.rows()[1].decision, Decision::Keep);
        assert_eq!(s.rows()[2].decision, Decision::Reject);
        assert_eq!(s.rows()[2].rating, stars(4));
        assert_eq!(s.rate_many(&[0, 1, 2], stars(4)), 0);
    }

    #[test]
    fn clearing_a_rating_does_not_decide() {
        let mut s = session();
        assert_eq!(s.rate_many(&[1], Rating::default()), 0);
        assert_eq!(s.rows()[1].decision, Decision::Undecided);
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
