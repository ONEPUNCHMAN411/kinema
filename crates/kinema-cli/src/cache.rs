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

use super::*;

pub struct FrameCache {
    dir: PathBuf,
    pub hits: u32,
    pub misses: u32,
    pub bytes_written: u64,
}

impl FrameCache {
    pub fn open(project: &Project) -> FrameCache {
        FrameCache {
            dir: project.dir.join(".kinema").join("cache").join("frames"),
            hits: 0,
            misses: 0,
            bytes_written: 0,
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
            } else {
                let _ = fs::remove_file(&tmp);
            }
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "hits": self.hits,
            "misses": self.misses,
            "bytes_written": self.bytes_written,
            "dir": self.dir.display().to_string(),
        })
    }
}
