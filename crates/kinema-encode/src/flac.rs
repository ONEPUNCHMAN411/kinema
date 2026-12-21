//! A native FLAC encoder (RFC 9639), so every platform can write lossless sound into its MP4s.
//!
//! Fixed-size blocks of 4096 samples, 24-bit, 1 to 8 channels. Each subframe is constant, verbatim or
//! a fixed predictor of order 0 to 4 with partitioned Rice residuals; stereo also tries mid/side.
//! The choice is by exact coded size, so the output is deterministic on every machine.
//! Channel order for surround is FLAC's own: 5.1 is L R C LFE Ls Rs, 7.1 is L R C LFE Lb Rb Ls Rs.

pub const BLOCK: usize = 4096;
pub const BITS: u32 = 24;

/// One coded frame and how many samples (per channel) it holds.
pub struct Packet {
    pub data: Vec<u8>,
    pub samples: u32,
}

#[derive(Default)]
struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: u64, bits: u32) {
        debug_assert!(bits <= 32);
        if bits == 0 {
            return;
        }
        self.acc = (self.acc << bits) | (v & ((1u64 << bits) - 1));
        self.n += bits;
        while self.n >= 8 {
            self.n -= 8;
            self.out.push((self.acc >> self.n) as u8);
        }
        self.acc &= (1u64 << self.n) - 1;
    }
    fn unary(&mut self, mut zeros: u32) {
        while zeros >= 32 {
            self.put(0, 32);
            zeros -= 32;
        }
        self.put(1, zeros + 1);
    }
    fn align(&mut self) {
        if self.n > 0 {
            self.put(0, 8 - self.n);
        }
    }
}

fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |mut c, &b| {
        c ^= b;
        for _ in 0..8 {
            c = if c & 0x80 != 0 { (c << 1) ^ 0x07 } else { c << 1 };
        }
        c
    })
}

fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0u16, |mut c, &b| {
        c ^= u16::from(b) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 { (c << 1) ^ 0x8005 } else { c << 1 };
        }
        c
    })
}

/// The extended UTF-8 coding FLAC uses for frame numbers.
fn utf8_number(v: u32) -> Vec<u8> {
    if v < 0x80 {
        return vec![v as u8];
    }
    let mut extra = 1;
    while extra < 5 && v >= 1u32 << (5 * extra + 6) {
        extra += 1;
    }
    let lead = (0xffu32 << (7 - extra)) as u8;
    let mut out = vec![lead | (v >> (6 * extra)) as u8];
    for i in (0..extra).rev() {
        out.push(0x80 | ((v >> (6 * i)) & 0x3f) as u8);
    }
    out
}

/// f32 in [-1, 1] to 24-bit signed.
pub fn quantise(x: f32) -> i32 {
    if x.is_nan() {
        return 0;
    }
    (f64::from(x) * 8_388_608.0).round().clamp(-8_388_608.0, 8_388_607.0) as i32
}

fn fixed_residual(x: &[i32], order: usize) -> Vec<i64> {
    let at = |i: usize| i64::from(x[i]);
    (order..x.len())
        .map(|i| match order {
            0 => at(i),
            1 => at(i) - at(i - 1),
            2 => at(i) - 2 * at(i - 1) + at(i - 2),
            3 => at(i) - 3 * at(i - 1) + 3 * at(i - 2) - at(i - 3),
            _ => at(i) - 4 * at(i - 1) + 6 * at(i - 2) - 4 * at(i - 3) + at(i - 4),
        })
        .collect()
}

fn fold(r: i64) -> u64 {
    ((r << 1) ^ (r >> 63)) as u64
}

/// Best Rice parameter for one partition and its exact size in bits.
fn rice(part: &[u64]) -> (u32, u64) {
    let sum: u64 = part.iter().sum();
    let mean = sum / part.len().max(1) as u64;
    let guess = 63u32.saturating_sub(mean.max(1).leading_zeros());
    let mut best = (0, u64::MAX);
    for k in guess.saturating_sub(1)..=(guess + 2).min(30) {
        let bits = part.iter().map(|&v| (v >> k) + 1 + u64::from(k)).sum::<u64>();
        if bits < best.1 {
            best = (k, bits);
        }
    }
    best
}

enum Coding {
    Constant,
    Verbatim,
    Fixed { order: usize, folded: Vec<u64>, partition_order: u32, params: Vec<u32> },
}

struct Subframe {
    coding: Coding,
    bits: u64,
}

fn plan(x: &[i32], bps: u32) -> Subframe {
    let n = x.len();
    if x.iter().all(|&v| v == x[0]) {
        return Subframe { coding: Coding::Constant, bits: 8 + u64::from(bps) };
    }
    let mut best = Subframe { coding: Coding::Verbatim, bits: 8 + n as u64 * u64::from(bps) };
    for order in 0..=4usize.min(n - 1) {
        let folded: Vec<u64> = fixed_residual(x, order).into_iter().map(fold).collect();
        // A residual must fit in 32 bits signed (RFC 9639, section 9.2.7.3).
        if folded.iter().any(|&v| v > u64::from(u32::MAX) - 1) {
            continue;
        }
        for p in 0..=6u32 {
            let parts = 1usize << p;
            if !n.is_multiple_of(parts) || n / parts <= order {
                break;
            }
            let len = n / parts;
            let (mut at, mut bits, mut params) = (0usize, 8 + (order as u64) * u64::from(bps) + 6, Vec::with_capacity(parts));
            for i in 0..parts {
                let take = if i == 0 { len - order } else { len };
                let (k, b) = rice(&folded[at..at + take]);
                at += take;
                bits += 5 + b;
                params.push(k);
            }
            if bits < best.bits {
                best = Subframe { coding: Coding::Fixed { order, folded: folded.clone(), partition_order: p, params }, bits };
            }
        }
    }
    best
}

fn write_subframe(b: &mut Bits, x: &[i32], bps: u32, sf: &Subframe) {
    let put = |b: &mut Bits, v: i32| b.put(v as i64 as u64, bps);
    match &sf.coding {
        Coding::Constant => {
            b.put(0, 8);
            put(b, x[0]);
        }
        Coding::Verbatim => {
            b.put(0b0000_0010, 8);
            x.iter().for_each(|&v| put(b, v));
        }
        Coding::Fixed { order, folded, partition_order, params } => {
            b.put(((0b001000 | *order as u64) << 1) & 0xff, 8);
            x[..*order].iter().for_each(|&v| put(b, v));
            b.put(1, 2); // 5-bit Rice parameters
            b.put(u64::from(*partition_order), 4);
            let len = x.len() >> partition_order;
            let mut at = 0;
            for (i, &k) in params.iter().enumerate() {
                let take = if i == 0 { len - order } else { len };
                b.put(u64::from(k), 5);
                for &v in &folded[at..at + take] {
                    b.unary((v >> k) as u32);
                    b.put(v, k);
                }
                at += take;
            }
        }
    }
}

/// Code one block. `channels[c]` holds that channel's samples, all the same length (1 to 4096).
fn frame(channels: &[Vec<i32>], number: u32) -> Vec<u8> {
    let n = channels[0].len();
    let mut plans: Vec<(Vec<i32>, u32, Subframe)> = channels.iter().map(|c| (c.clone(), BITS, plan(c, BITS))).collect();
    let mut assignment = channels.len() as u64 - 1;
    if channels.len() == 2 {
        let mid: Vec<i32> = channels[0].iter().zip(&channels[1]).map(|(l, r)| (l + r) >> 1).collect();
        let side: Vec<i32> = channels[0].iter().zip(&channels[1]).map(|(l, r)| l - r).collect();
        let (pm, ps) = (plan(&mid, BITS), plan(&side, BITS + 1));
        if pm.bits + ps.bits < plans[0].2.bits + plans[1].2.bits {
            assignment = 0b1010;
            plans = vec![(mid, BITS, pm), (side, BITS + 1, ps)];
        }
    }
    let mut b = Bits::default();
    b.put(0xfff8, 16);
    b.put(if n == BLOCK { 0b1100 } else { 0b0111 }, 4);
    b.put(0, 4); // sample rate: from STREAMINFO
    b.put(assignment, 4);
    b.put(0b110, 3); // 24 bits
    b.put(0, 1);
    for byte in utf8_number(number) {
        b.put(u64::from(byte), 8);
    }
    if n != BLOCK {
        b.put(n as u64 - 1, 16);
    }
    let c = crc8(&b.out);
    b.put(u64::from(c), 8);
    for (x, bps, sf) in &plans {
        write_subframe(&mut b, x, *bps, sf);
    }
    b.align();
    let c = crc16(&b.out);
    b.put(u64::from(c), 16);
    b.out
}

/// Encoder state for a stream fed in arbitrary interleaved pieces.
pub struct Encoder {
    rate: u32,
    channels: usize,
    pending: Vec<f32>,
    packets: Vec<Packet>,
    total: u64,
}

impl Encoder {
    pub fn new(rate: u32, channels: u16) -> Self {
        Encoder { rate, channels: usize::from(channels), pending: Vec::new(), packets: Vec::new(), total: 0 }
    }

    /// Interleaved samples; must be whole frames.
    pub fn push(&mut self, interleaved: &[f32]) {
        self.pending.extend_from_slice(interleaved);
        let block = BLOCK * self.channels;
        let whole = self.pending.len() / block * block;
        let ready: Vec<f32> = self.pending.drain(..whole).collect();
        ready.chunks_exact(block).for_each(|c| self.emit(c));
    }

    fn emit(&mut self, interleaved: &[f32]) {
        let n = interleaved.len() / self.channels;
        let split: Vec<Vec<i32>> = (0..self.channels)
            .map(|c| interleaved.iter().skip(c).step_by(self.channels).map(|&x| quantise(x)).collect())
            .collect();
        let data = frame(&split, self.packets.len() as u32);
        self.packets.push(Packet { data, samples: n as u32 });
        self.total += n as u64;
    }

    /// Flush the last short block. Returns the packets and the 34-byte STREAMINFO.
    pub fn finish(mut self) -> (Vec<Packet>, [u8; 34]) {
        let rest = std::mem::take(&mut self.pending);
        if !rest.is_empty() {
            self.emit(&rest);
        }
        let sizes = self.packets.iter().map(|p| p.data.len() as u64);
        let mut b = Bits::default();
        b.put(BLOCK as u64, 16);
        b.put(BLOCK as u64, 16);
        b.put(sizes.clone().min().unwrap_or(0), 24);
        b.put(sizes.max().unwrap_or(0), 24);
        b.put(u64::from(self.rate), 20);
        b.put(self.channels as u64 - 1, 3);
        b.put(u64::from(BITS) - 1, 5);
        b.put(self.total >> 32 & 0xf, 4);
        b.put(self.total & 0xffff_ffff, 32);
        for _ in 0..4 {
            b.put(0, 32); // MD5 0: not computed, which the format allows
        }
        (self.packets, b.out.try_into().expect("STREAMINFO is 34 bytes"))
    }
}

/// A standalone `.flac` file.
pub fn to_file(packets: &[Packet], info: &[u8; 34]) -> Vec<u8> {
    let mut out = b"fLaC\x80\x00\x00\x22".to_vec();
    out.extend_from_slice(info);
    packets.iter().for_each(|p| out.extend_from_slice(&p.data));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_checksums() {
        assert_eq!(crc8(b"123456789"), 0xf4);
        assert_eq!(crc16(b"123456789"), 0xfee8);
    }

    #[test]
    fn frame_numbers_use_extended_utf8() {
        assert_eq!(utf8_number(0x7f), [0x7f]);
        assert_eq!(utf8_number(0x80), [0xc2, 0x80]);
        assert_eq!(utf8_number(0x7ff), [0xdf, 0xbf]);
        assert_eq!(utf8_number(0x800), [0xe0, 0xa0, 0x80]);
        assert_eq!(utf8_number(0x1_0000), [0xf0, 0x90, 0x80, 0x80]);
    }

    #[test]
    fn streaminfo_holds_rate_channels_and_length() {
        let mut e = Encoder::new(48_000, 6);
        e.push(&vec![0.1; 5000 * 6]);
        let (packets, info) = e.finish();
        assert_eq!(packets.iter().map(|p| p.samples).collect::<Vec<_>>(), [4096, 904]);
        assert_eq!(u32::from_be_bytes([0, info[10], info[11], info[12]]) >> 4, 48_000);
        assert_eq!((info[12] >> 1 & 7) + 1, 6);
        assert_eq!(u32::from_be_bytes([info[14], info[15], info[16], info[17]]), 5000);
    }

    #[test]
    fn a_smooth_tone_compresses_well_below_pcm() {
        let mut e = Encoder::new(48_000, 1);
        let x: Vec<f32> = (0..48_000).map(|i| (f64::from(i) * 0.05).sin() as f32 * 0.5).collect();
        e.push(&x);
        let (packets, _) = e.finish();
        let bytes: usize = packets.iter().map(|p| p.data.len()).sum();
        assert!(bytes < 48_000 * 3 * 2 / 3, "{bytes}");
    }
}
