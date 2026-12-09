//! Which rows the list shows: filters by decision, rating, colour label and tag
//! (FLT-03, FLT-04). Pure logic. All parts combine with AND.

use crate::decision::Decision;
use crate::session::Row;
use crate::tags::{Label, Rating, tag_key};

/// A set of conditions a row must all meet. The default has no conditions and shows every file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Filter {
    /// Only files with this decision.
    pub decision: Option<Decision>,
    /// Only files rated at least this much. 0 stars means any rating.
    pub min_rating: Rating,
    /// Only files with this label. `Some(Label::None)` means unlabelled files only.
    pub label: Option<Label>,
    /// Only files with this tag, compared ignoring case.
    pub tag: Option<String>,
}

impl Filter {
    /// A filter that shows everything.
    pub fn new() -> Self {
        Self::default()
    }

    /// Requires this decision (`None` removes the condition).
    pub fn with_decision(mut self, decision: Option<Decision>) -> Self {
        self.decision = decision;
        self
    }

    /// Requires at least this rating (0 stars removes the condition).
    pub fn with_min_rating(mut self, rating: Rating) -> Self {
        self.min_rating = rating;
        self
    }

    /// Requires this label (`None` removes the condition; `Some(Label::None)` means unlabelled).
    pub fn with_label(mut self, label: Option<Label>) -> Self {
        self.label = label;
        self
    }

    /// Requires this tag (`None` removes the condition).
    pub fn with_tag(mut self, tag: Option<String>) -> Self {
        self.tag = tag;
        self
    }

    /// True if any condition is set, so the filter can hide files.
    pub fn is_active(&self) -> bool {
        *self != Self::default()
    }

    /// True if `row` meets every condition.
    pub fn matches(&self, row: &Row) -> bool {
        self.decision.is_none_or(|wanted| row.decision == wanted)
            && row.rating >= self.min_rating
            && self.label.is_none_or(|wanted| row.label == wanted)
            && self.tag.as_deref().is_none_or(|wanted| {
                let key = tag_key(wanted.trim());
                row.tags.iter().any(|name| tag_key(name) == key)
            })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::file_entry::{FileEntry, FileKind};
    use crate::session::FileState;
    use crate::tags::TagSet;

    fn stars(n: u8) -> Rating {
        Rating::new(n).expect("valid rating")
    }

    fn row(decision: Decision, rating: u8, label: Label, tags: &[&str]) -> Row {
        let mut set = TagSet::new();
        for tag in tags {
            set.insert(tag).expect("valid tag");
        }
        Row::new(
            FileEntry {
                path: PathBuf::from("/f/a.jpg"),
                size: 1,
                modified: None,
                created: None,
                kind: FileKind::from_path(std::path::Path::new("a.jpg")),
            },
            FileState {
                decision,
                rating: stars(rating),
                label,
                tags: set,
            },
        )
    }

    #[test]
    fn default_matches_everything_and_is_inactive() {
        let f = Filter::default();
        assert!(!f.is_active());
        assert!(f.matches(&row(Decision::Undecided, 0, Label::None, &[])));
        assert!(f.matches(&row(Decision::Reject, 5, Label::Red, &["x"])));
    }

    #[test]
    fn decision_alone() {
        let f = Filter::new().with_decision(Some(Decision::Keep));
        assert!(f.is_active());
        assert!(f.matches(&row(Decision::Keep, 0, Label::None, &[])));
        assert!(!f.matches(&row(Decision::Reject, 0, Label::None, &[])));
    }

    #[test]
    fn rating_is_at_least() {
        let f = Filter::new().with_min_rating(stars(3));
        assert!(f.is_active());
        assert!(!f.matches(&row(Decision::Keep, 2, Label::None, &[])));
        assert!(f.matches(&row(Decision::Keep, 3, Label::None, &[])));
        assert!(f.matches(&row(Decision::Keep, 5, Label::None, &[])));
    }

    #[test]
    fn label_alone_and_none_means_unlabelled() {
        let red = Filter::new().with_label(Some(Label::Red));
        assert!(red.matches(&row(Decision::Keep, 0, Label::Red, &[])));
        assert!(!red.matches(&row(Decision::Keep, 0, Label::Blue, &[])));
        assert!(!red.matches(&row(Decision::Keep, 0, Label::None, &[])));

        let none = Filter::new().with_label(Some(Label::None));
        assert!(none.is_active());
        assert!(none.matches(&row(Decision::Keep, 0, Label::None, &[])));
        assert!(!none.matches(&row(Decision::Keep, 0, Label::Red, &[])));
    }

    #[test]
    fn tag_is_case_insensitive() {
        let f = Filter::new().with_tag(Some("SKY".to_string()));
        assert!(f.is_active());
        assert!(f.matches(&row(Decision::Keep, 0, Label::None, &["sea", "Sky"])));
        assert!(!f.matches(&row(Decision::Keep, 0, Label::None, &["sea"])));
        assert!(!f.matches(&row(Decision::Keep, 0, Label::None, &[])));
    }

    #[test]
    fn parts_combine_with_and() {
        let f = Filter::new()
            .with_decision(Some(Decision::Keep))
            .with_min_rating(stars(4))
            .with_label(Some(Label::Green))
            .with_tag(Some("trip".to_string()));
        assert!(f.matches(&row(Decision::Keep, 4, Label::Green, &["Trip"])));
        assert!(!f.matches(&row(Decision::Reject, 4, Label::Green, &["Trip"])));
        assert!(!f.matches(&row(Decision::Keep, 3, Label::Green, &["Trip"])));
        assert!(!f.matches(&row(Decision::Keep, 4, Label::Red, &["Trip"])));
        assert!(!f.matches(&row(Decision::Keep, 4, Label::Green, &[])));
    }
}
