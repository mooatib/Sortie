//! Thumbnails stored as PNG files in one directory, keyed by a hash of the file's identity.
//! The cache only ever touches files inside its own directory.

use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use image::{ImageFormat, RgbaImage};

use super::Thumbnail;
use crate::FileEntry;

/// Distinguishes temp files written at the same moment by different threads.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Extension of finished cache entries. Anything else in the directory is not ours to prune.
const ENTRY_EXT: &str = "png";

/// A directory of cached thumbnails.
#[derive(Debug, Clone)]
pub struct ThumbnailDiskCache {
    dir: PathBuf,
}

impl ThumbnailDiskCache {
    /// A cache in `dir`. The directory is created when the first entry is written.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The directory the cache writes to.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The cached thumbnail for `entry` at `max_side`, or `None` on a miss. A corrupt or
    /// unreadable cache file counts as a miss, so the caller just regenerates it.
    pub fn get(&self, entry: &FileEntry, max_side: u32) -> Option<Thumbnail> {
        let bytes = fs::read(self.entry_path(entry, max_side)).ok()?;
        let image = image::load_from_memory_with_format(&bytes, ImageFormat::Png).ok()?;
        let rgba = image.into_rgba8();
        let (width, height) = rgba.dimensions();
        Some(Thumbnail {
            width,
            height,
            rgba: rgba.into_raw(),
        })
    }

    /// Stores `thumbnail` for `entry`. It is written under a temporary name and renamed,
    /// so a reader never sees a half-written file.
    pub fn put(&self, entry: &FileEntry, max_side: u32, thumbnail: &Thumbnail) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let target = self.entry_path(entry, max_side);
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp = self.dir.join(format!(".{}-{id}.tmp", std::process::id()));

        let result = self
            .write_png(&temp, thumbnail)
            .and_then(|()| fs::rename(&temp, &target));
        if result.is_err() {
            // Best effort: do not leave a half file behind. Only our own temp file is removed.
            let _ = fs::remove_file(&temp);
        }
        result
    }

    /// Deletes the oldest-modified entries until the entries total at most `max_bytes`.
    /// Returns the number of bytes left. Files that are not cache entries are left alone.
    pub fn prune(&self, max_bytes: u64) -> io::Result<u64> {
        let mut entries = Vec::new();
        let mut total = 0u64;
        for item in fs::read_dir(&self.dir)? {
            let Ok(item) = item else { continue };
            let path = item.path();
            let ext = path.extension().and_then(|e| e.to_str());
            if ext == Some("tmp") {
                // Left behind by a crash between create and rename. Only dot-files named by
                // `put` and older than a minute (so a write in progress is safe) are removed.
                let stale = item
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .ok()
                    .and_then(|time| time.elapsed().ok())
                    .is_some_and(|age| age.as_secs() > 60);
                if stale
                    && path
                        .file_name()
                        .is_some_and(|n| n.as_encoded_bytes().starts_with(b"."))
                {
                    let _ = fs::remove_file(&path);
                }
                continue;
            }
            if ext != Some(ENTRY_EXT) {
                continue;
            }
            let Ok(meta) = item.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            total += meta.len();
            entries.push((modified, meta.len(), path));
        }
        entries.sort();
        for (_, len, path) in entries {
            if total <= max_bytes {
                break;
            }
            // A file that vanished or cannot be removed is skipped; the budget is best effort.
            if fs::remove_file(&path).is_ok() {
                total -= len;
            }
        }
        Ok(total)
    }

    /// Path of the cache file for `entry`: `<hex key>.png` inside the cache directory.
    fn entry_path(&self, entry: &FileEntry, max_side: u32) -> PathBuf {
        self.dir
            .join(format!("{}.{ENTRY_EXT}", key(entry, max_side)))
    }

    fn write_png(&self, path: &Path, thumbnail: &Thumbnail) -> io::Result<()> {
        // `from_raw` borrows nothing: it takes the Vec. A clone is needed because `put`
        // only has `&Thumbnail`; thumbnails are small (at most 256x256x4 bytes).
        let image = RgbaImage::from_raw(thumbnail.width, thumbnail.height, thumbnail.rgba.clone())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bad thumbnail size"))?;
        let file = File::create(path)?;
        let mut writer = BufWriter::new(file);
        image
            .write_to(&mut writer, ImageFormat::Png)
            .map_err(io::Error::other)?;
        use io::Write;
        writer.flush()
    }
}

/// Hex blake3 of the path bytes, size, modification time and `max_side`. Changing any of
/// them gives a different key, so an edited file never shows a stale thumbnail.
fn key(entry: &FileEntry, max_side: u32) -> String {
    let mut hasher = blake3::Hasher::new();
    // `as_encoded_bytes` works for non-UTF-8 paths on every platform.
    hasher.update(entry.path.as_os_str().as_encoded_bytes());
    hasher.update(&[0]);
    hasher.update(&entry.size.to_le_bytes());
    hasher.update(&entry.mtime_ns().to_le_bytes());
    hasher.update(&max_side.to_le_bytes());
    hasher.finalize().to_hex().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn entry(path: &str, size: u64, mtime_secs: u64) -> FileEntry {
        FileEntry {
            path: PathBuf::from(path),
            size,
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(mtime_secs)),
            created: None,
            kind: crate::FileKind::Image,
        }
    }

    fn thumb(width: u32, height: u32) -> Thumbnail {
        Thumbnail {
            width,
            height,
            rgba: (0..width * height * 4).map(|i| (i % 251) as u8).collect(),
        }
    }

    #[test]
    fn miss_then_hit_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cache = ThumbnailDiskCache::new(dir.path().join("thumbs"));
        let e = entry("/photos/a.jpg", 100, 5);
        assert_eq!(cache.get(&e, 256), None);
        let t = thumb(8, 4);
        cache.put(&e, 256, &t).expect("put");
        assert_eq!(cache.get(&e, 256), Some(t));
    }

    #[test]
    fn changed_size_mtime_or_max_side_is_a_miss() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cache = ThumbnailDiskCache::new(dir.path());
        let e = entry("/photos/a.jpg", 100, 5);
        cache.put(&e, 256, &thumb(4, 4)).expect("put");
        assert!(cache.get(&entry("/photos/a.jpg", 101, 5), 256).is_none());
        assert!(cache.get(&entry("/photos/a.jpg", 100, 6), 256).is_none());
        assert!(cache.get(&e, 128).is_none());
        assert!(cache.get(&e, 256).is_some());
    }

    #[test]
    fn corrupt_entry_is_a_miss() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cache = ThumbnailDiskCache::new(dir.path());
        let e = entry("/photos/a.jpg", 100, 5);
        fs::write(cache.entry_path(&e, 256), b"garbage").expect("write");
        assert_eq!(cache.get(&e, 256), None);
    }

    #[test]
    fn no_temp_files_remain_after_put() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cache = ThumbnailDiskCache::new(dir.path());
        cache
            .put(&entry("/a.jpg", 1, 1), 256, &thumb(4, 4))
            .expect("put");
        let names: Vec<_> = fs::read_dir(dir.path())
            .expect("read_dir")
            .map(|e| e.expect("entry").file_name())
            .collect();
        assert_eq!(names.len(), 1);
        assert!(names[0].to_string_lossy().ends_with(".png"));
    }

    #[test]
    fn missing_cache_dir_is_created() {
        let dir = tempfile::tempdir().expect("tempdir");
        let nested = dir.path().join("a").join("b");
        let cache = ThumbnailDiskCache::new(&nested);
        cache
            .put(&entry("/a.jpg", 1, 1), 256, &thumb(4, 4))
            .expect("put");
        assert!(nested.is_dir());
    }

    #[test]
    fn prune_removes_oldest_until_under_budget() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cache = ThumbnailDiskCache::new(dir.path());
        let mut sizes = Vec::new();
        for i in 0..5u64 {
            let e = entry(&format!("/p/{i}.jpg"), i, i);
            cache.put(&e, 256, &thumb(16, 16)).expect("put");
            let path = cache.entry_path(&e, 256);
            sizes.push(fs::metadata(&path).expect("meta").len());
            // Spread the modification times so "oldest" is well defined.
            let when = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 + i);
            File::options()
                .write(true)
                .open(&path)
                .expect("open")
                .set_modified(when)
                .expect("set_modified");
        }
        let total: u64 = sizes.iter().sum();
        let budget = total - sizes[0] - sizes[1] + 1;
        let left = cache.prune(budget).expect("prune");
        assert!(left <= budget);
        assert!(cache.get(&entry("/p/0.jpg", 0, 0), 256).is_none());
        assert!(cache.get(&entry("/p/1.jpg", 1, 1), 256).is_none());
        assert!(cache.get(&entry("/p/4.jpg", 4, 4), 256).is_some());
    }
}
