//! A content-addressed frame cache.
//!
//! A frame is a pure function of its inputs, and `deps::hash_frame` names those inputs, so
//! a rendered frame can be stored under its hash and reused whenever the same hash comes
//! round again, in any later run. Editing a layer that is not on screen at a frame, or a
//! comp that frame does not show, leaves that frame's hash alone, which is how a re-render
//! after a small edit only redraws what the edit reached.
//!
//! Frames are kept as PNGs: raw 1080p RGBA is 8 MB a frame, where a typical motion-graphics
//! frame is a fraction of that. A file that does not read back as the expected size is
//! treated as a miss and replaced, never trusted.
//!
//! With a budget set, the oldest frames are dropped once the directory exceeds it. Without
//! one nothing is dropped, which is what every earlier version did.

use super::*;

pub struct FrameCache {
    dir: PathBuf,
    pub hits: u32,
    pub misses: u32,
    pub bytes_written: u64,
    /// Budget for the cached PNGs; `None` keeps everything.
    max_bytes: Option<u64>,
    /// What the directory holds, tracked so pruning does not walk it on every frame.
    resident: u64,
    pub pruned: u32,
    pub pruned_bytes: u64,
}

impl FrameCache {
    pub fn open(project: &Project, max_bytes: Option<u64>) -> FrameCache {
        let dir = project.dir.join(".kinema").join("cache").join("frames");
        let resident = dir_bytes(&dir);
        FrameCache {
            dir,
            hits: 0,
            misses: 0,
            bytes_written: 0,
            max_bytes,
            resident,
            pruned: 0,
            pruned_bytes: 0,
        }
    }

    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.png"))
    }

    /// The cached frame as straight RGBA8, if there is one of the right size.
    pub fn get(&mut self, key: &str, width: u32, height: u32) -> Option<Vec<u8>> {
        let bytes = fs::read(self.path(key)).ok()?;
        match kinema_media::image::decode_image(&bytes) {
            Ok(img) if img.width == width && img.height == height => {
                self.hits += 1;
                Some(img.rgba)
            }
            _ => None,
        }
    }

    /// Store a frame's PNG. Written to a temporary name and renamed, so a crash or a second
    /// process never leaves a half-written file that could be read back as a frame.
    pub fn put(&mut self, key: &str, png: &[u8]) {
        self.misses += 1;
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let tmp = self.dir.join(format!("{key}.{}.tmp", std::process::id()));
        if fs::write(&tmp, png).is_ok() {
            if fs::rename(&tmp, self.path(key)).is_ok() {
                self.bytes_written += png.len() as u64;
                self.resident += png.len() as u64;
                let keep = self.path(key);
                self.prune(&keep);
            } else {
                let _ = fs::remove_file(&tmp);
            }
        }
    }

    /// Drop the oldest frames until the directory fits the budget. The frame just written is
    /// never dropped: a render's own frames are the ones it is about to encode.
    fn prune(&mut self, keep: &Path) {
        let Some(budget) = self.max_bytes else { return };
        if self.resident <= budget {
            return;
        }
        let mut entries: Vec<(std::time::SystemTime, u64, PathBuf)> = match fs::read_dir(&self.dir)
        {
            Ok(rd) => rd
                .filter_map(|e| e.ok())
                .filter_map(|e| {
                    let path = e.path();
                    if path == keep || path.extension().and_then(|x| x.to_str()) != Some("png") {
                        return None;
                    }
                    let meta = e.metadata().ok()?;
                    Some((meta.modified().ok()?, meta.len(), path))
                })
                .collect(),
            Err(_) => return,
        };
        entries.sort_by_key(|(t, _, _)| *t);
        for (_, len, path) in entries {
            if self.resident <= budget {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                self.resident = self.resident.saturating_sub(len);
                self.pruned += 1;
                self.pruned_bytes += len;
            }
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "hits": self.hits,
            "misses": self.misses,
            "bytes_written": self.bytes_written,
            "resident_bytes": self.resident,
            "budget_bytes": self.max_bytes,
            "pruned": self.pruned,
            "pruned_bytes": self.pruned_bytes,
            "dir": self.dir.display().to_string(),
        })
    }
}

/// Total size of the PNGs in `dir`; zero when it does not exist yet.
fn dir_bytes(dir: &Path) -> u64 {
    match fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .filter_map(|e| e.metadata().ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum(),
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kinema-cache-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn at(dir: &Path, budget: Option<u64>) -> FrameCache {
        FrameCache {
            dir: dir.to_path_buf(),
            hits: 0,
            misses: 0,
            bytes_written: 0,
            max_bytes: budget,
            resident: dir_bytes(dir),
            pruned: 0,
            pruned_bytes: 0,
        }
    }

    #[test]
    fn a_budget_drops_the_oldest_frames_and_keeps_the_newest() {
        let dir = scratch("budget");
        let mut cache = at(&dir, Some(1000));
        for i in 0..4 {
            // Distinct mtimes: pruning orders by them, and the filesystem's clock is coarse
            // enough that four writes in the same tick would tie.
            std::thread::sleep(std::time::Duration::from_millis(10));
            cache.put(&format!("frame{i}"), &vec![i as u8; 400]);
        }
        assert!(cache.pruned >= 1, "nothing was pruned");
        assert_eq!(
            cache.resident,
            dir_bytes(&dir),
            "tracked size drifted from the directory"
        );
        assert!(
            cache.resident <= 1000,
            "still over budget: {}",
            cache.resident
        );
        assert!(
            dir.join("frame3.png").exists(),
            "the frame just written must survive its own prune"
        );
        assert!(
            !dir.join("frame0.png").exists(),
            "the oldest frame should be gone"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn without_a_budget_nothing_is_dropped() {
        let dir = scratch("unbounded");
        let mut cache = at(&dir, None);
        for i in 0..4 {
            cache.put(&format!("frame{i}"), &vec![0u8; 4096]);
        }
        assert_eq!(cache.pruned, 0);
        for i in 0..4 {
            assert!(
                dir.join(format!("frame{i}.png")).exists(),
                "frame{i} was dropped"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_frame_larger_than_the_whole_budget_is_still_written() {
        let dir = scratch("oversized");
        let mut cache = at(&dir, Some(100));
        cache.put("big", &vec![0u8; 4000]);
        assert!(dir.join("big.png").exists(), "the current frame must land");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_directory_reads_as_empty() {
        let dir = std::env::temp_dir().join(format!("kinema-cache-gone-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(dir_bytes(&dir), 0);
    }
}
