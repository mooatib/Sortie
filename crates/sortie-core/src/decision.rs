//! Keep / Reject decisions and the counters shown in the left panel.

/// A photographer's verdict on one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Decision {
    /// No verdict yet. A file with no verdict, rating, label or tags has no database row.
    #[default]
    Undecided,
    /// Keep the file.
    Keep,
    /// Reject the file (moved to `_rejected` later, Phase D).
    Reject,
}

impl Decision {
    /// Integer used in the database. `Undecided` is 0, stored when a file has a rating, label or tags but no verdict.
    pub fn to_db(self) -> i64 {
        match self {
            Self::Undecided => 0,
            Self::Keep => 1,
            Self::Reject => 2,
        }
    }

    /// Reads the integer from the database. Unknown values count as undecided.
    pub fn from_db(value: i64) -> Self {
        match value {
            1 => Self::Keep,
            2 => Self::Reject,
            _ => Self::Undecided,
        }
    }
}

/// Totals shown in the left panel (LST-04, TAG-05).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counters {
    /// Number of files in the folder.
    pub total: usize,
    /// Files marked Keep.
    pub kept: usize,
    /// Files marked Reject.
    pub rejected: usize,
    /// Files with no decision.
    pub undecided: usize,
}

impl Counters {
    /// Counts decisions over an iterator, one item per file.
    pub fn from_decisions(decisions: impl Iterator<Item = Decision>) -> Self {
        decisions.fold(Self::default(), |mut counters, decision| {
            counters.total += 1;
            match decision {
                Decision::Keep => counters.kept += 1,
                Decision::Reject => counters.rejected += 1,
                Decision::Undecided => counters.undecided += 1,
            }
            counters
        })
    }
}
