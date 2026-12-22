use std::io;
use std::path::PathBuf;
use std::time::SystemTime;

use crate::FileEntry;

pub mod disk_cache;
pub mod failures;
pub mod generate;
pub mod grid;

pub use disk_cache::ThumbnailDiskCache;
pub use failures::ThumbFailures;
pub use generate::{DEFAULT_MAX_SIDE, Thumbnail, generate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThumbStamp {
    size: u64,
    modified: Option<SystemTime>,
}

impl ThumbStamp {
    pub fn of(entry: &FileEntry) -> Self {
        Self {
            size: entry.size,
            modified: entry.modified,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ThumbnailError {
    #[error("cannot read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("no thumbnail for {path}")]
    Unsupported { path: PathBuf },
    #[error("{path} is too large to decode")]
    TooLarge { path: PathBuf },
    #[error("invalid pixel buffer for {path}")]
    InvalidBuffer { path: PathBuf },
    #[error("cannot decode {path}: {source}")]
    Decode {
        path: PathBuf,
        #[source]
        source: image::ImageError,
    },
}

pub fn load(
    entry: &FileEntry,
    max_side: u32,
    cache: &ThumbnailDiskCache,
) -> Result<Thumbnail, ThumbnailError> {
    if let Some(hit) = cache.get(entry, max_side) {
        return Ok(hit);
    }
    let thumbnail = generate(&entry.path, max_side)?;
    let _ = cache.put(entry, max_side, &thumbnail);
    Ok(thumbnail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FileKind;
    use image::ImageEncoder;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::time::Instant;

    fn sample_jpeg(width: u32, height: u32) -> Vec<u8> {
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        for y in 0..height {
            for x in 0..width {
                let noise = (x.wrapping_mul(31) ^ y.wrapping_mul(17)) as u8;
                rgb.extend_from_slice(&[(x / 7) as u8, (y / 5) as u8, noise]);
            }
        }
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut out)
            .write_image(&rgb, width, height, image::ExtendedColorType::Rgb8)
            .expect("encode jpeg");
        out
    }

    fn entry_for(path: std::path::PathBuf) -> FileEntry {
        let meta = std::fs::metadata(&path).expect("metadata");
        FileEntry {
            size: meta.len(),
            modified: meta.modified().ok(),
            created: None,
            kind: FileKind::Image,
            path,
        }
    }

    #[test]
    fn load_fills_the_cache_then_serves_from_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("a.jpg");
        std::fs::write(&path, sample_jpeg(640, 480)).expect("write");
        let entry = entry_for(path.clone());
        let cache = ThumbnailDiskCache::new(dir.path().join("cache"));
        let first = load(&entry, 256, &cache).expect("load");
        assert!(cache.get(&entry, 256).is_some());
        std::fs::remove_file(&path).expect("remove");
        assert_eq!(load(&entry, 256, &cache).expect("cached"), first);
    }

    fn run_pool(
        entries: &[FileEntry],
        cache: &ThumbnailDiskCache,
        threads: usize,
        screenful: usize,
    ) -> (f64, f64, f64) {
        let start = Instant::now();
        let next = AtomicUsize::new(0);
        let (tx, rx) = mpsc::channel();
        let (mut first, mut screen) = (0.0, 0.0);
        std::thread::scope(|scope| {
            for _ in 0..threads {
                let tx = tx.clone();
                let next = &next;
                scope.spawn(move || {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(entry) = entries.get(i) else { break };
                        let ok = load(entry, DEFAULT_MAX_SIDE, cache).is_ok();
                        let _ = tx.send(ok);
                    }
                });
            }
            drop(tx);
            for (done, ok) in rx.iter().enumerate() {
                assert!(ok);
                if done == 0 {
                    first = start.elapsed().as_secs_f64();
                }
                if done + 1 == screenful {
                    screen = start.elapsed().as_secs_f64();
                }
            }
        });
        (first, screen, start.elapsed().as_secs_f64())
    }

    #[test]
    #[ignore = "measurement: takes a while and prints timings"]
    fn thumbnails_for_5000_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let jpeg = sample_jpeg(4000, 3000);
        let mut entries = Vec::new();
        for i in 0..5000 {
            let path = dir.path().join(format!("img_{i:05}.jpg"));
            std::fs::write(&path, &jpeg).expect("write");
            entries.push(entry_for(path));
        }
        let cache = ThumbnailDiskCache::new(dir.path().join("cache"));
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        println!("{} files of 4000x3000, {threads} threads", entries.len());
        let (first, screen, total) = run_pool(&entries, &cache, threads, 50);
        println!("cold: first {first:.3}s, first 50 {screen:.3}s, all {total:.3}s");
        let (first, screen, total) = run_pool(&entries, &cache, threads, 50);
        println!("warm: first {first:.3}s, first 50 {screen:.3}s, all {total:.3}s");
    }
}

#[cfg(test)]
mod stamp_tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::ThumbStamp;
    use crate::{FileEntry, FileKind};

    fn entry(size: u64, secs: Option<u64>) -> FileEntry {
        FileEntry {
            path: "a.jpg".into(),
            size,
            modified: secs.map(|s| UNIX_EPOCH + Duration::from_secs(s)),
            created: None,
            kind: FileKind::from_path(std::path::Path::new("a.jpg")),
        }
    }

    #[test]
    fn same_size_and_mtime_match() {
        assert_eq!(
            ThumbStamp::of(&entry(10, Some(5))),
            ThumbStamp::of(&entry(10, Some(5)))
        );
    }

    #[test]
    fn changed_size_differs() {
        assert_ne!(
            ThumbStamp::of(&entry(10, Some(5))),
            ThumbStamp::of(&entry(11, Some(5)))
        );
    }

    #[test]
    fn changed_mtime_differs() {
        assert_ne!(
            ThumbStamp::of(&entry(10, Some(5))),
            ThumbStamp::of(&entry(10, Some(6)))
        );
        assert_ne!(
            ThumbStamp::of(&entry(10, Some(5))),
            ThumbStamp::of(&entry(10, None))
        );
    }
}
