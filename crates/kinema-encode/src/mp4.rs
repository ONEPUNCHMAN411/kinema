//! ISO BMFF writer for one AV1 video track, plus the AV1 bitstream reading it needs.
//!
//! The file layout is faststart: `ftyp`, then `moov` (all sample tables), then `mdat`.
//! Every sample is one temporal unit with its temporal delimiter removed, as the
//! AV1-in-ISOBMFF rules require. Each sample is its own chunk, so `stsc` has one entry.

use std::io::{self, Write};

/// One coded temporal unit.
pub struct Sample {
    pub data: Vec<u8>,
    pub key: bool,
}

/// The fields of the sequence header that the `av1C` box and sample entry repeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeqInfo {
    pub profile: u8,
    /// `seq_level_idx` of operating point 0.
    pub level: u8,
    /// `seq_tier` of operating point 0.
    pub tier: u8,
    pub high_bitdepth: bool,
    pub twelve_bit: bool,
    pub mono: bool,
    pub subsampling_x: bool,
    pub subsampling_y: bool,
    pub chroma_sample_position: u8,
}

/// Everything the moov needs about the video track.
pub struct Track<'a> {
    pub width: u32,
    pub height: u32,
    /// `(num, den)`: the frame rate. Frame duration is `den / num` seconds.
    pub fps: (u32, u32),
    pub seq: SeqInfo,
    /// The sequence header OBU (with its header and size field), as `av1C` configOBUs.
    pub config_obus: &'a [u8],
}

/// One OBU split out of a packet.
pub struct Obu<'a> {
    pub kind: u8,
    /// The OBU including its header.
    pub whole: &'a [u8],
    pub payload: &'a [u8],
}

pub const OBU_SEQUENCE_HEADER: u8 = 1;
pub const OBU_TEMPORAL_DELIMITER: u8 = 2;

fn leb128(data: &[u8]) -> Result<(usize, usize), String> {
    let mut value: u64 = 0;
    for (i, &byte) in data.iter().take(8).enumerate() {
        value |= u64::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return usize::try_from(value)
                .map(|v| (v, i + 1))
                .map_err(|_| "OBU size does not fit in memory".to_string());
        }
    }
    Err("truncated leb128 size".to_string())
}

/// Split a low-overhead AV1 packet into its OBUs. Every OBU must carry a size field,
/// except possibly the last one, which then runs to the end of the packet.
pub fn split_obus(data: &[u8]) -> Result<Vec<Obu<'_>>, String> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let header = data[at];
        if header & 0x80 != 0 {
            return Err("OBU forbidden bit is set".to_string());
        }
        let kind = (header >> 3) & 0x0f;
        let has_extension = header & 0x04 != 0;
        let has_size = header & 0x02 != 0;
        let mut payload_at = at + 1 + usize::from(has_extension);
        if payload_at > data.len() {
            return Err("OBU header runs past the packet".to_string());
        }
        let end = if has_size {
            let (size, used) = leb128(&data[payload_at..])?;
            payload_at += used;
            payload_at
                .checked_add(size)
                .filter(|&e| e <= data.len())
                .ok_or_else(|| "OBU size runs past the packet".to_string())?
        } else {
            data.len()
        };
        out.push(Obu {
            kind,
            whole: &data[at..end],
            payload: &data[payload_at..end],
        });
        at = end;
    }
    Ok(out)
}

/// The packet with every temporal delimiter OBU removed.
pub fn strip_temporal_delimiters(packet: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(packet.len());
    for obu in split_obus(packet)? {
        if obu.kind != OBU_TEMPORAL_DELIMITER {
            out.extend_from_slice(obu.whole);
        }
    }
    Ok(out)
}

/// The first sequence header OBU in a packet, if there is one.
pub fn find_sequence_header(packet: &[u8]) -> Result<Option<Obu<'_>>, String> {
    Ok(split_obus(packet)?
        .into_iter()
        .find(|o| o.kind == OBU_SEQUENCE_HEADER))
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn f(&mut self, n: u32) -> Result<u64, String> {
        let mut value = 0u64;
        for _ in 0..n {
            let byte = *self
                .data
                .get(self.pos >> 3)
                .ok_or_else(|| "sequence header ends early".to_string())?;
            let bit = (byte >> (7 - (self.pos & 7))) & 1;
            value = (value << 1) | u64::from(bit);
            self.pos += 1;
        }
        Ok(value)
    }

    fn flag(&mut self) -> Result<bool, String> {
        Ok(self.f(1)? == 1)
    }

    fn uvlc(&mut self) -> Result<u64, String> {
        let mut leading = 0u32;
        while !self.flag()? {
            leading += 1;
            if leading >= 32 {
                return Ok(u64::from(u32::MAX));
            }
        }
        Ok(self.f(leading)? + (1u64 << leading) - 1)
    }
}

struct ColorInfo {
    high_bitdepth: bool,
    twelve_bit: bool,
    mono: bool,
    subsampling_x: bool,
    subsampling_y: bool,
    chroma_sample_position: u8,
}

fn color_config(b: &mut Bits<'_>, profile: u8) -> Result<ColorInfo, String> {
    let high_bitdepth = b.flag()?;
    let mut twelve_bit = false;
    if profile == 2 && high_bitdepth {
        twelve_bit = b.flag()?;
    }
    let mono = if profile == 1 { false } else { b.flag()? };
    let (primaries, transfer, matrix) = if b.flag()? {
        (b.f(8)?, b.f(8)?, b.f(8)?)
    } else {
        (2, 2, 2)
    };
    if mono {
        b.f(1)?; // color_range
        return Ok(ColorInfo {
            high_bitdepth,
            twelve_bit,
            mono,
            subsampling_x: true,
            subsampling_y: true,
            chroma_sample_position: 0,
        });
    }
    let (subsampling_x, subsampling_y, chroma_sample_position);
    if primaries == 1 && transfer == 13 && matrix == 0 {
        // sRGB as identity matrix: 4:4:4, full range, no position.
        b.f(1)?;
        subsampling_x = false;
        subsampling_y = false;
        chroma_sample_position = 0;
    } else {
        b.f(1)?; // color_range
        if profile == 0 {
            subsampling_x = true;
            subsampling_y = true;
        } else if profile == 1 {
            subsampling_x = false;
            subsampling_y = false;
        } else if profile == 2 && twelve_bit {
            subsampling_x = b.flag()?;
            subsampling_y = if subsampling_x { b.flag()? } else { false };
        } else {
            subsampling_x = true;
            subsampling_y = false;
        }
        chroma_sample_position = if subsampling_x && subsampling_y {
            b.f(2)? as u8
        } else {
            0
        };
    }
    b.f(1)?; // separate_uv_delta_q
    Ok(ColorInfo {
        high_bitdepth,
        twelve_bit,
        mono,
        subsampling_x,
        subsampling_y,
        chroma_sample_position,
    })
}

/// Read the fields of a sequence header OBU payload (AV1 section 5.5), as far as the
/// `av1C` box needs them. Timing info and decoder model info are parsed and skipped.
pub fn parse_sequence_header(payload: &[u8]) -> Result<SeqInfo, String> {
    let mut b = Bits {
        data: payload,
        pos: 0,
    };
    let profile = b.f(3)? as u8;
    let _still_picture = b.flag()?;
    let reduced = b.flag()?;
    let (level, tier) = if reduced {
        (b.f(5)? as u8, 0)
    } else {
        let timing_info_present = b.flag()?;
        let mut decoder_model_present = false;
        let mut buffer_delay_length = 0u32;
        if timing_info_present {
            b.f(32)?; // num_units_in_display_tick
            b.f(32)?; // time_scale
            if b.flag()? {
                b.uvlc()?; // num_ticks_per_picture_minus_1
            }
            decoder_model_present = b.flag()?;
            if decoder_model_present {
                buffer_delay_length = b.f(5)? as u32 + 1;
                b.f(32)?; // num_units_in_decoding_tick
                b.f(5)?; // buffer_removal_time_length_minus_1
                b.f(5)?; // frame_presentation_time_length_minus_1
            }
        }
        let initial_display_delay_present = b.flag()?;
        let operating_points = b.f(5)? + 1;
        let mut first = (0u8, 0u8);
        for i in 0..operating_points {
            b.f(12)?; // operating_point_idc
            let level = b.f(5)? as u8;
            let tier = if level > 7 { b.f(1)? as u8 } else { 0 };
            if i == 0 {
                first = (level, tier);
            }
            if decoder_model_present && b.flag()? {
                b.f(buffer_delay_length)?; // decoder_buffer_delay
                b.f(buffer_delay_length)?; // encoder_buffer_delay
                b.f(1)?; // low_delay_mode_flag
            }
            if initial_display_delay_present && b.flag()? {
                b.f(4)?;
            }
        }
        first
    };
    let width_bits = b.f(4)? as u32 + 1;
    let height_bits = b.f(4)? as u32 + 1;
    b.f(width_bits)?; // max_frame_width_minus_1
    b.f(height_bits)?; // max_frame_height_minus_1
    let frame_id_numbers_present = if reduced { false } else { b.flag()? };
    if frame_id_numbers_present {
        b.f(4)?;
        b.f(3)?;
    }
    b.f(3)?; // use_128x128, enable_filter_intra, enable_intra_edge
    if !reduced {
        b.f(4)?; // interintra, masked, warped, dual_filter
        let enable_order_hint = b.flag()?;
        if enable_order_hint {
            b.f(2)?; // jnt_comp, ref_frame_mvs
        }
        let choose_screen_content_tools = b.flag()?;
        let force_screen_content_tools = if choose_screen_content_tools {
            2
        } else {
            b.f(1)?
        };
        if force_screen_content_tools > 0 && !b.flag()? {
            b.f(1)?; // seq_force_integer_mv
        }
        if enable_order_hint {
            b.f(3)?; // order_hint_bits_minus_1
        }
    }
    b.f(3)?; // enable_superres, enable_cdef, enable_restoration
    let color = color_config(&mut b, profile)?;
    Ok(SeqInfo {
        profile,
        level,
        tier,
        high_bitdepth: color.high_bitdepth,
        twelve_bit: color.twelve_bit,
        mono: color.mono,
        subsampling_x: color.subsampling_x,
        subsampling_y: color.subsampling_y,
        chroma_sample_position: color.chroma_sample_position,
    })
}

/// Big-endian payload builder.
#[derive(Default)]
struct Body(Vec<u8>);

impl Body {
    fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    fn u16(&mut self, v: u16) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn u64(&mut self, v: u64) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn bytes(&mut self, v: &[u8]) -> &mut Self {
        self.0.extend_from_slice(v);
        self
    }
    fn matrix(&mut self) -> &mut Self {
        for v in [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
            self.u32(v);
        }
        self
    }
}

fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let len = u32::try_from(8 + body.len()).expect("box larger than 4 GiB");
    let mut out = Vec::with_capacity(len as usize);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out
}

fn full_box(kind: &[u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(4 + body.len());
    b.push(version);
    b.extend_from_slice(&flags.to_be_bytes()[1..]);
    b.extend_from_slice(body);
    boxed(kind, &b)
}

fn ftyp() -> Vec<u8> {
    let mut b = Body::default();
    b.bytes(b"isom").u32(512);
    b.bytes(b"isom")
        .bytes(b"iso2")
        .bytes(b"av01")
        .bytes(b"mp41");
    boxed(b"ftyp", &b.0)
}

fn too_long() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "clip is too long for 32-bit MP4 durations",
    )
}

/// The `moov` box. `base` is the file offset of the first sample; `co64` selects 64-bit
/// chunk offsets. The length does not depend on `base`, so it can be measured first.
fn build_moov(track: &Track<'_>, samples: &[Sample], base: u64, co64: bool) -> io::Result<Vec<u8>> {
    let n = samples.len() as u64;
    let (num, den) = (u64::from(track.fps.0), u64::from(track.fps.1));
    // Media timescale is the frame rate numerator, so each sample lasts exactly `den` ticks.
    let media_ticks = n * den;
    let movie_ticks = (media_ticks * 1000 + num / 2) / num;
    let media_dur = u32::try_from(media_ticks).map_err(|_| too_long())?;
    let movie_dur = u32::try_from(movie_ticks).map_err(|_| too_long())?;
    let timescale = u32::try_from(num).map_err(|_| too_long())?;
    let delta = u32::try_from(den).map_err(|_| too_long())?;
    let (w, h) = (track.width, track.height);

    let mut mvhd = Body::default();
    mvhd.u32(0).u32(0).u32(1000).u32(movie_dur);
    mvhd.u32(0x0001_0000).u16(0x0100).u16(0).u32(0).u32(0);
    mvhd.matrix();
    for _ in 0..6 {
        mvhd.u32(0);
    }
    mvhd.u32(2); // next_track_ID
    let mvhd = full_box(b"mvhd", 0, 0, &mvhd.0);

    let mut tkhd = Body::default();
    tkhd.u32(0).u32(0).u32(1).u32(0).u32(movie_dur);
    tkhd.u32(0).u32(0).u16(0).u16(0).u16(0).u16(0);
    tkhd.matrix();
    tkhd.u32(w << 16).u32(h << 16);
    let tkhd = full_box(b"tkhd", 0, 0x0000_0003, &tkhd.0);

    let mut mdhd = Body::default();
    mdhd.u32(0).u32(0).u32(timescale).u32(media_dur);
    mdhd.u16(0x55c4).u16(0); // language "und", pre_defined
    let mdhd = full_box(b"mdhd", 0, 0, &mdhd.0);

    let mut hdlr = Body::default();
    hdlr.u32(0).bytes(b"vide").u32(0).u32(0).u32(0);
    hdlr.bytes(b"VideoHandler\0");
    let hdlr = full_box(b"hdlr", 0, 0, &hdlr.0);

    let mut vmhd = Body::default();
    vmhd.u16(0).u16(0).u16(0).u16(0);
    let vmhd = full_box(b"vmhd", 0, 1, &vmhd.0);

    let url = full_box(b"url ", 0, 1, &[]);
    let mut dref = Body::default();
    dref.u32(1).bytes(&url);
    let dinf = boxed(b"dinf", &full_box(b"dref", 0, 0, &dref.0));

    // Sample entry: VisualSampleEntry fields, then the av1C and colr boxes.
    let s = track.seq;
    let mut entry = Body::default();
    entry.bytes(&[0; 6]).u16(1).u16(0).u16(0);
    entry.u32(0).u32(0).u32(0);
    entry.u16(w as u16).u16(h as u16);
    entry.u32(0x0048_0000).u32(0x0048_0000).u32(0);
    entry.u16(1);
    entry.bytes(&[0; 32]);
    entry.u16(0x0018).u16(0xffff);
    let mut av1c = Body::default();
    av1c.u8(0x81); // marker 1, version 1
    av1c.u8((s.profile << 5) | (s.level & 0x1f));
    av1c.u8((s.tier << 7)
        | (u8::from(s.high_bitdepth) << 6)
        | (u8::from(s.twelve_bit) << 5)
        | (u8::from(s.mono) << 4)
        | (u8::from(s.subsampling_x) << 3)
        | (u8::from(s.subsampling_y) << 2)
        | (s.chroma_sample_position & 3));
    av1c.u8(0); // no initial_presentation_delay
    av1c.bytes(track.config_obus);
    entry.bytes(&boxed(b"av1C", &av1c.0));
    let mut colr = Body::default();
    colr.bytes(b"nclx").u16(1).u16(1).u16(1); // BT.709 primaries, transfer, matrix
    colr.u8(0); // full_range_flag 0: limited
    entry.bytes(&boxed(b"colr", &colr.0));
    let av01 = boxed(b"av01", &entry.0);
    let mut stsd = Body::default();
    stsd.u32(1).bytes(&av01);
    let stsd = full_box(b"stsd", 0, 0, &stsd.0);

    let mut stts = Body::default();
    stts.u32(1).u32(samples.len() as u32).u32(delta);
    let stts = full_box(b"stts", 0, 0, &stts.0);

    let mut stsc = Body::default();
    stsc.u32(1).u32(1).u32(1).u32(1); // one sample per chunk
    let stsc = full_box(b"stsc", 0, 0, &stsc.0);

    let mut sizes = Body::default();
    sizes.u32(0).u32(samples.len() as u32);
    let mut offsets_at = base;
    let mut offsets = Vec::with_capacity(samples.len());
    for sample in samples {
        let size = u32::try_from(sample.data.len()).map_err(|_| too_long())?;
        sizes.u32(size);
        offsets.push(offsets_at);
        offsets_at += u64::from(size);
    }
    let stsz = full_box(b"stsz", 0, 0, &sizes.0);

    let mut chunk = Body::default();
    chunk.u32(samples.len() as u32);
    let stco = if co64 {
        for &o in &offsets {
            chunk.u64(o);
        }
        full_box(b"co64", 0, 0, &chunk.0)
    } else {
        for &o in &offsets {
            chunk.u32(u32::try_from(o).map_err(|_| too_long())?);
        }
        full_box(b"stco", 0, 0, &chunk.0)
    };

    let keys: Vec<u32> = samples
        .iter()
        .enumerate()
        .filter(|(_, s)| s.key)
        .map(|(i, _)| i as u32 + 1)
        .collect();
    let mut stss = Body::default();
    stss.u32(keys.len() as u32);
    for k in keys {
        stss.u32(k);
    }
    let stss = full_box(b"stss", 0, 0, &stss.0);

    let mut stbl = Vec::new();
    for part in [&stsd, &stts, &stsc, &stsz, &stco, &stss] {
        stbl.extend_from_slice(part);
    }
    let stbl = boxed(b"stbl", &stbl);
    let minf = boxed(b"minf", &[vmhd, dinf, stbl].concat());
    let mdia = boxed(b"mdia", &[mdhd, hdlr, minf].concat());
    let trak = boxed(b"trak", &[tkhd, mdia].concat());
    Ok(boxed(b"moov", &[mvhd, trak].concat()))
}

/// Write the whole file: ftyp, moov, mdat. Returns the number of bytes written.
pub fn write_mp4<W: Write>(out: &mut W, track: &Track<'_>, samples: &[Sample]) -> io::Result<u64> {
    if samples.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "no samples"));
    }
    let mut total: u64 = 0;
    for s in samples {
        let len = u32::try_from(s.data.len()).map_err(|_| too_long())?;
        total += u64::from(len);
    }
    let ftyp = ftyp();
    let mdat_header: u64 = if total + 8 > u64::from(u32::MAX) {
        16
    } else {
        8
    };
    let mut co64 = false;
    let (moov, base) = loop {
        let probe = build_moov(track, samples, 0, co64)?;
        let base = ftyp.len() as u64 + probe.len() as u64 + mdat_header;
        if !co64 && base + total > u64::from(u32::MAX) {
            co64 = true;
            continue;
        }
        break (build_moov(track, samples, base, co64)?, base);
    };

    out.write_all(&ftyp)?;
    out.write_all(&moov)?;
    if mdat_header == 8 {
        out.write_all(&((total + 8) as u32).to_be_bytes())?;
        out.write_all(b"mdat")?;
    } else {
        out.write_all(&1u32.to_be_bytes())?;
        out.write_all(b"mdat")?;
        out.write_all(&(total + 16).to_be_bytes())?;
    }
    for s in samples {
        out.write_all(&s.data)?;
    }
    Ok(base + total)
}
