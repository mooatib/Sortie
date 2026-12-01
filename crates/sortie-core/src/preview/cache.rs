//! A least-recently-used cache with a byte budget. It holds any value with a known size,
//! so it can be tested without real images.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Default budget for cached previews: 512 MB.
pub const DEFAULT_BUDGET: usize = 512 * 1024 * 1024;

/// One cached value with its size and the time it was last used.
struct Entry<V> {
    value: V,
    bytes: usize,
    last_used: u64,
}

/// Keeps values keyed by path, evicting the least recently used when over the byte budget.
pub struct PreviewCache<V> {
    entries: HashMap<PathBuf, Entry<V>>,
    budget: usize,
    used: usize,
    /// Increases on every access. Larger means more recent.
    clock: u64,
}

impl<V> PreviewCache<V> {
    /// An empty cache that keeps at most `budget` bytes (one value is always kept).
    pub fn new(budget: usize) -> Self {
        Self {
            entries: HashMap::new(),
            budget,
            used: 0,
            clock: 0,
        }
    }

    /// Returns the value for `path` and marks it as recently used.
    pub fn get(&mut self, path: &Path) -> Option<&V> {
        self.clock += 1;
        let clock = self.clock;
        let entry = self.entries.get_mut(path)?;
        entry.last_used = clock;
        Some(&entry.value)
    }

    /// True if `path` is cached. Does not change recency.
    pub fn contains(&self, path: &Path) -> bool {
        self.entries.contains_key(path)
    }

    /// Stores `value` (of `bytes` size) for `path`, then evicts the least recently used
    /// values until the budget is met. Returns the values that left the cache, including
    /// a value this key replaced, so the caller can free them.
    pub fn insert(&mut self, path: PathBuf, value: V, bytes: usize) -> Vec<V> {
        self.clock += 1;
        let mut removed = Vec::new();
        if let Some(old) = self.entries.remove(&path) {
            self.used -= old.bytes;
            removed.push(old.value);
        }
        self.used += bytes;
        self.entries.insert(
            path,
            Entry {
                value,
                bytes,
                last_used: self.clock,
            },
        );
        while self.used > self.budget && self.entries.len() > 1 {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            if let Some(entry) = self.entries.remove(&oldest) {
                self.used -= entry.bytes;
                removed.push(entry.value);
            }
        }
        removed
    }

    /// Number of cached values.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when nothing is cached.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Total bytes of the cached values.
    pub fn used_bytes(&self) -> usize {
        self.used
    }
}

/// Positions to prefetch around `position` in a list of `len` items. For each distance up
/// to `radius`, the next position comes before the previous one.
pub fn neighbours(position: usize, len: usize, radius: usize) -> Vec<usize> {
    if position >= len {
        return Vec::new();
    }
    let mut out = Vec::new();
    for distance in 1..=radius {
        if let Some(next) = position.checked_add(distance).filter(|&next| next < len) {
            out.push(next);
        }
        if let Some(previous) = position.checked_sub(distance) {
            out.push(previous);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(name: &str) -> PathBuf {
        PathBuf::from(name)
    }

    #[test]
    fn evicts_least_recently_used_first() {
        let mut cache = PreviewCache::new(30);
        cache.insert(path("a"), 1, 10);
        cache.insert(path("b"), 2, 10);
        cache.insert(path("c"), 3, 10);
        // Touch "a" so "b" becomes the oldest.
        assert_eq!(cache.get(&path("a")), Some(&1));
        let removed = cache.insert(path("d"), 4, 10);
        assert_eq!(removed, vec![2]);
        assert!(cache.contains(&path("a")));
        assert!(!cache.contains(&path("b")));
        assert_eq!(cache.used_bytes(), 30);
    }

    #[test]
    fn reinsert_replaces_value_and_refreshes_recency() {
        let mut cache = PreviewCache::new(20);
        cache.insert(path("a"), 1, 10);
        cache.insert(path("b"), 2, 10);
        // Re-inserting "a" makes it the newest, and returns the old value.
        let replaced = cache.insert(path("a"), 9, 10);
        assert_eq!(replaced, vec![1]);
        assert_eq!(cache.len(), 2);
        let removed = cache.insert(path("c"), 3, 10);
        assert_eq!(removed, vec![2]);
        assert_eq!(cache.get(&path("a")), Some(&9));
    }

    #[test]
    fn keeps_a_single_value_even_when_it_exceeds_the_budget() {
        let mut cache = PreviewCache::new(5);
        let removed = cache.insert(path("big"), 1, 100);
        assert!(removed.is_empty());
        assert!(cache.contains(&path("big")));
    }

    #[test]
    fn neighbours_at_both_ends() {
        assert_eq!(neighbours(0, 3, 1), vec![1]);
        assert_eq!(neighbours(2, 3, 1), vec![1]);
        assert_eq!(neighbours(1, 3, 1), vec![2, 0]);
        assert_eq!(neighbours(0, 1, 1), Vec::<usize>::new());
        assert_eq!(neighbours(5, 3, 1), Vec::<usize>::new());
        assert_eq!(neighbours(2, 6, 2), vec![3, 1, 4, 0]);
    }
}
