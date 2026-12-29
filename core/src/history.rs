use std::collections::VecDeque;
use std::path::PathBuf;

use crate::session::FileState;

pub(crate) const MAX_UNDO_STEPS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreviousMark {
    pub path: PathBuf,
    pub size: u64,
    pub mtime_ns: i64,
    pub state: FileState,
}

pub(crate) type Step = Vec<PreviousMark>;

#[derive(Debug, Default)]
pub(crate) struct MarkHistory {
    steps: VecDeque<Step>,
}

impl MarkHistory {
    pub fn record(&mut self, step: Step) {
        if step.is_empty() {
            return;
        }
        self.steps.push_back(step);
        if self.steps.len() > MAX_UNDO_STEPS {
            self.steps.pop_front();
        }
    }

    pub fn take_latest(&mut self, is_present: impl Fn(&PreviousMark) -> bool) -> Option<Step> {
        let at = self
            .steps
            .iter()
            .rposition(|step| step.iter().any(&is_present))?;
        let step = self.steps.remove(at)?;
        let (present, absent): (Step, Step) = step.into_iter().partition(&is_present);
        if !absent.is_empty() {
            self.steps.insert(at, absent);
        }
        Some(present)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn step(name: &str) -> Step {
        vec![PreviousMark {
            path: PathBuf::from(name),
            size: 1,
            mtime_ns: 2,
            state: FileState::default(),
        }]
    }

    fn any(_: &PreviousMark) -> bool {
        true
    }

    #[test]
    fn steps_come_back_newest_first() {
        let mut history = MarkHistory::default();
        history.record(step("a"));
        history.record(step("b"));
        assert_eq!(history.take_latest(any), Some(step("b")));
        assert_eq!(history.take_latest(any), Some(step("a")));
        assert_eq!(history.take_latest(any), None);
    }

    #[test]
    fn an_empty_step_is_not_recorded() {
        let mut history = MarkHistory::default();
        history.record(Vec::new());
        assert_eq!(history.take_latest(any), None);
    }

    #[test]
    fn a_step_whose_files_are_absent_is_kept_for_later() {
        let mut history = MarkHistory::default();
        history.record(step("here"));
        history.record(step("away"));
        let here = |mark: &PreviousMark| mark.path.as_path() == Path::new("here");
        assert_eq!(history.take_latest(here), Some(step("here")));
        assert_eq!(history.take_latest(here), None);
        assert_eq!(history.take_latest(any), Some(step("away")));
    }

    #[test]
    fn the_absent_part_of_a_step_stays_in_place() {
        let mut history = MarkHistory::default();
        history.record(step("older"));
        history.record([step("here"), step("away")].concat());
        let here = |mark: &PreviousMark| mark.path.as_path() == Path::new("here");
        assert_eq!(history.take_latest(here), Some(step("here")));
        assert_eq!(history.take_latest(here), None);
        assert_eq!(history.take_latest(any), Some(step("away")));
        assert_eq!(history.take_latest(any), Some(step("older")));
    }

    #[test]
    fn the_oldest_steps_are_dropped() {
        let mut history = MarkHistory::default();
        for ix in 0..=MAX_UNDO_STEPS {
            history.record(step(&ix.to_string()));
        }
        let left: Vec<Step> = std::iter::from_fn(|| history.take_latest(any)).collect();
        assert_eq!(left.len(), MAX_UNDO_STEPS);
        assert_eq!(left.last(), Some(&step("1")));
    }
}
