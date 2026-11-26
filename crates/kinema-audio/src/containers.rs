//! Randomised containers: the same cue never sounds mechanically identical twice.
//!
//! A container is a short list of interchangeable takes. `pick_variant` walks the list
//! deterministically from a seed and a cue index, never repeating a take inside the last
//! `no_repeat` picks. `variation` gives each placement a small pitch, timing and gain offset.
//! Everything is a pure function of its inputs, so a film's sound is reproducible.

/// SplitMix64: a small, well-distributed deterministic generator.
pub fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn hash(seed: u64, index: usize, salt: u64) -> u64 {
    splitmix64(seed ^ splitmix64(index as u64 ^ salt))
}

fn unit(h: u64) -> f64 {
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// A deterministic take from a container for one cue.
///
/// `candidates` is the pool; the returned value is an index into it. `no_repeat` is the number
/// of previous picks that may not be chosen again (clamped to one less than the pool size, so a
/// choice always exists). The sequence for a given seed and pool is stable.
pub fn pick_variant(candidates: &[String], cue_index: usize, seed: u64, no_repeat: usize) -> usize {
    if candidates.is_empty() {
        return 0;
    }
    let window = no_repeat.min(candidates.len().saturating_sub(1));
    let mut history: Vec<usize> = Vec::new();
    for i in 0..=cue_index {
        let forbidden = &history[history.len().saturating_sub(window)..];
        let allowed: Vec<usize> = (0..candidates.len())
            .filter(|c| !forbidden.contains(c))
            .collect();
        let h = hash(seed, i, 0x636F_6E74_6169_6E65);
        let pick = allowed[(h % allowed.len() as u64) as usize];
        history.push(pick);
    }
    *history.last().unwrap_or(&0)
}

/// The small differences a container applies to one placement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Variation {
    /// Playback pitch, -1.5 to 1.5 semitones.
    pub pitch_semitones: f64,
    /// Later start, 0 to 30 ms.
    pub start_offset_ms: f64,
    /// Gain, -1.5 to 0 dB.
    pub gain_db: f64,
}

/// A deterministic variation for one cue. The ranges are kept small so a repeated take still
/// reads as the same object, not a different sound.
pub fn variation(seed: u64, index: usize) -> Variation {
    let a = unit(hash(seed, index, 0x7069_7463_6800_0001));
    let b = unit(hash(seed, index, 0x6F66_6673_6574_0001));
    let c = unit(hash(seed, index, 0x6761_696E_5F64_6201));
    Variation {
        pitch_semitones: -1.5 + 3.0 * a,
        start_offset_ms: 30.0 * b,
        gain_db: -1.5 + 1.5 * c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool() -> Vec<String> {
        ["a.wav", "b.wav", "c.wav", "d.wav"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    #[test]
    fn a_hundred_picks_never_repeat_within_two() {
        let pool = pool();
        let mut picks = Vec::new();
        for i in 0..100 {
            picks.push(pick_variant(&pool, i, 42, 2));
        }
        for (i, w) in picks.windows(2).enumerate() {
            assert_ne!(w[0], w[1], "repeat at {i}");
        }
        for (i, w) in picks.windows(3).enumerate() {
            assert_ne!(w[0], w[2], "repeat within two at {i}");
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_sequence() {
        let pool = pool();
        let a: Vec<usize> = (0..100).map(|i| pick_variant(&pool, i, 42, 2)).collect();
        let b: Vec<usize> = (0..100).map(|i| pick_variant(&pool, i, 42, 2)).collect();
        assert_eq!(a, b);
    }

    #[test]
    fn the_window_is_clamped_for_a_single_take() {
        let one = vec!["only.wav".to_string()];
        for i in 0..10 {
            assert_eq!(pick_variant(&one, i, 7, 5), 0);
        }
    }

    #[test]
    fn variation_stays_in_its_ranges_and_is_stable() {
        for i in 0..50 {
            let v = variation(99, i);
            assert!((-1.5..=1.5).contains(&v.pitch_semitones), "{v:?}");
            assert!((0.0..=30.0).contains(&v.start_offset_ms), "{v:?}");
            assert!((-1.5..=0.0).contains(&v.gain_db), "{v:?}");
            assert_eq!(v, variation(99, i));
        }
    }
}
