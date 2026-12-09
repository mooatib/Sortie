#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Decision {
    #[default]
    Undecided,
    Keep,
    Reject,
}

impl Decision {
    pub fn to_db(self) -> i64 {
        match self {
            Self::Undecided => 0,
            Self::Keep => 1,
            Self::Reject => 2,
        }
    }

    pub fn from_db(value: i64) -> Self {
        match value {
            1 => Self::Keep,
            2 => Self::Reject,
            _ => Self::Undecided,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counters {
    pub total: usize,
    pub kept: usize,
    pub rejected: usize,
    pub undecided: usize,
}

impl Counters {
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
