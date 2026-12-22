use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::ThumbnailError;

pub const MAX_ATTEMPTS: u32 = 3;
pub const BASE_BACKOFF: Duration = Duration::from_secs(2);

impl ThumbnailError {
    pub fn is_transient(&self) -> bool {
        match self {
            ThumbnailError::Io { source, .. } => !matches!(
                source.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ),
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum State {
    Retry { attempts: u32, not_before: Instant },
    Permanent,
}

#[derive(Debug, Default)]
pub struct ThumbFailures {
    states: HashMap<PathBuf, State>,
}

impl ThumbFailures {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(
        &mut self,
        path: &Path,
        error: &ThumbnailError,
        now: Instant,
    ) -> Option<Duration> {
        let previous = match self.states.get(path) {
            Some(State::Retry { attempts, .. }) => *attempts,
            _ => 0,
        };
        let attempts = previous + 1;
        if !error.is_transient() || attempts >= MAX_ATTEMPTS {
            self.states.insert(path.to_path_buf(), State::Permanent);
            return None;
        }
        let delay = BASE_BACKOFF * 2u32.pow(previous);
        self.states.insert(
            path.to_path_buf(),
            State::Retry {
                attempts,
                not_before: now + delay,
            },
        );
        Some(delay)
    }

    pub fn mark_permanent(&mut self, path: &Path) {
        self.states.insert(path.to_path_buf(), State::Permanent);
    }

    pub fn is_blocked(&self, path: &Path, now: Instant) -> bool {
        match self.states.get(path) {
            None => false,
            Some(State::Permanent) => true,
            Some(State::Retry { not_before, .. }) => now < *not_before,
        }
    }

    pub fn has_failed(&self, path: &Path) -> bool {
        self.states.contains_key(path)
    }

    pub fn clear(&mut self) {
        self.states.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn io_error(kind: io::ErrorKind) -> ThumbnailError {
        ThumbnailError::Io {
            path: PathBuf::from("a.jpg"),
            source: io::Error::from(kind),
        }
    }

    #[test]
    fn transient_io_error_is_retried_after_backoff() {
        let mut failures = ThumbFailures::new();
        let path = Path::new("a.jpg");
        let now = Instant::now();
        let delay = failures.record(path, &io_error(io::ErrorKind::PermissionDenied), now);
        assert_eq!(delay, Some(BASE_BACKOFF));
        assert!(failures.is_blocked(path, now));
        assert!(!failures.is_blocked(path, now + BASE_BACKOFF));
        assert!(failures.has_failed(path));
    }

    #[test]
    fn backoff_doubles_and_stops_at_the_limit() {
        let mut failures = ThumbFailures::new();
        let path = Path::new("a.jpg");
        let now = Instant::now();
        let error = io_error(io::ErrorKind::PermissionDenied);
        assert_eq!(failures.record(path, &error, now), Some(BASE_BACKOFF));
        assert_eq!(failures.record(path, &error, now), Some(BASE_BACKOFF * 2));
        assert_eq!(failures.record(path, &error, now), None);
        assert!(failures.is_blocked(path, now + Duration::from_secs(3600)));
    }

    #[test]
    fn vanished_file_is_permanent_immediately() {
        let mut failures = ThumbFailures::new();
        let path = Path::new("a.jpg");
        let now = Instant::now();
        assert_eq!(
            failures.record(path, &io_error(io::ErrorKind::NotFound), now),
            None
        );
        assert!(failures.is_blocked(path, now + Duration::from_secs(3600)));
    }

    #[test]
    fn non_io_errors_are_permanent() {
        let mut failures = ThumbFailures::new();
        let path = Path::new("a.jpg");
        let error = ThumbnailError::TooLarge {
            path: path.to_path_buf(),
        };
        assert_eq!(failures.record(path, &error, Instant::now()), None);
        assert!(failures.is_blocked(path, Instant::now() + Duration::from_secs(3600)));
    }

    #[test]
    fn clear_forgets_failures() {
        let mut failures = ThumbFailures::new();
        let path = Path::new("a.jpg");
        failures.mark_permanent(path);
        failures.clear();
        assert!(!failures.has_failed(path));
        assert!(!failures.is_blocked(path, Instant::now()));
    }
}
