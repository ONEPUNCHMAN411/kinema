//! Where sounds come from: loudspeaker layouts, headphones, and the object master (ADM, ITU-R BS.2076).
//!
//! Directions are as heard: azimuth in degrees, 0 ahead, positive to the left (as the standards count),
//! elevation up. The scene side is x right, y up, z towards the viewer.

use std::f64::consts::PI;

pub type P3 = [f64; 3];

/// Loudspeakers in the order a WAV or MP4 keeps them. `None` is the bass channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout { Mono, Stereo, Headphones, Five, Seven, SevenFour }
impl Layout {
    pub fn parse(s: &str) -> Option<Layout> { Some(match s { "mono" => Layout::Mono, "stereo" => Layout::Stereo, "headphones" | "binaural" => Layout::Headphones, "5.1" => Layout::Five, "7.1" => Layout::Seven, "7.1.4" => Layout::SevenFour, _ => return None }) }
    pub fn name(self) -> &'static str { match self { Layout::Mono => "mono", Layout::Stereo => "stereo", Layout::Headphones => "headphones", Layout::Five => "5.1", Layout::Seven => "7.1", Layout::SevenFour => "7.1.4" } }
    pub fn speakers(self) -> Vec<Option<(f64, f64)>> {
        let f = |v: &[(f64, f64)]| v.iter().map(|p| Some(*p)).collect::<Vec<_>>();
        let front = || { let mut v = f(&[(30.0, 0.0), (-30.0, 0.0), (0.0, 0.0)]); v.push(None); v };
        match self {
            Layout::Mono => f(&[(0.0, 0.0)]),
            Layout::Stereo | Layout::Headphones => f(&[(30.0, 0.0), (-30.0, 0.0)]),
            Layout::Five => { let mut v = front(); v.extend(f(&[(110.0, 0.0), (-110.0, 0.0)])); v }
            Layout::Seven => { let mut v = front(); v.extend(f(&[(140.0, 0.0), (-140.0, 0.0), (90.0, 0.0), (-90.0, 0.0)])); v }
            Layout::SevenFour => { let mut v = front(); v.extend(f(&[(140.0, 0.0), (-140.0, 0.0), (90.0, 0.0), (-90.0, 0.0), (45.0, 45.0), (-45.0, 45.0), (135.0, 45.0), (-135.0, 45.0)])); v }
        }
    }
    pub fn channels(self) -> usize { self.speakers().len() }
    pub fn bass(self) -> Option<usize> { self.speakers().iter().position(Option::is_none) }
    /// How loud each speaker plays a sound from a direction. The powers add up to 1.
    /// `spread` 0 is a point, 1 all around.
    pub fn gains(self, az: f64, el: f64, spread: f64) -> Vec<f64> {
        let s = self.speakers();
        let mut p = vec![0.0; s.len()];
        let mut add = |az: f64, el: f64, w: f64| {
            if self == Layout::Mono { p[0] += w; return; }
            if s.len() == 2 {
                // In front as it is; behind folds to the front, and what is far to a side is fully there.
                let side = (az.to_radians().sin() * el.to_radians().cos()).clamp(-1.0, 1.0);
                let t = (side / 30f64.to_radians().sin().max(0.85)).clamp(-1.0, 1.0);
                let a = (t + 1.0) * PI / 4.0;
                p[0] += w * a.sin().powi(2);
                p[1] += w * a.cos().powi(2);
                return;
            }
            let ring = |high: bool| -> Vec<(usize, f64)> { let mut r: Vec<(usize, f64)> = s.iter().enumerate().filter_map(|(i, v)| v.filter(|v| (v.1 > 20.0) == high).map(|v| (i, v.0.rem_euclid(360.0)))).collect(); r.sort_by(|a, b| a.1.total_cmp(&b.1)); r };
            let mut on = |r: &[(usize, f64)], w: f64| {
                let a = az.rem_euclid(360.0);
                let n = r.len();
                let k = (0..n).find(|k| { let (x, y) = (r[*k].1, r[(*k + 1) % n].1); (a - x).rem_euclid(360.0) <= (y - x).rem_euclid(360.0) }).unwrap_or(0);
                let (x, y) = (r[k], r[(k + 1) % n]);
                let t = (a - x.1).rem_euclid(360.0) / (y.1 - x.1).rem_euclid(360.0);
                p[y.0] += w * (t * PI / 2.0).sin().powi(2);
                p[x.0] += w * (t * PI / 2.0).cos().powi(2);
            };
            let low = ring(false);
            let high = ring(true);
            let up = if high.is_empty() { 0.0 } else { ((el / 45.0).clamp(0.0, 1.0) * PI / 2.0).sin().powi(2) };
            // Straight above there is no direction: all around.
            let round = if high.is_empty() { (el.abs() / 90.0).powi(2) } else { ((el - 45.0) / 45.0).clamp(0.0, 1.0) };
            on(&low, w * (1.0 - up) * (1.0 - round));
            if up > 0.0 { on(&high, w * up * (1.0 - round)); }
            let to = if high.is_empty() { &low } else { &high };
            for q in to { p[q.0] += w * round / to.len() as f64; }
        };
        if spread <= 0.0 { add(az, el, 1.0); } else { const N: usize = 13; for k in 0..N { let o = (k as f64 / (N - 1) as f64 - 0.5) * 360.0 * spread.min(1.0) * (N - 1) as f64 / N as f64; add(az + o, el * (1.0 - spread.min(1.0)), 1.0 / N as f64); } }
        p.iter().map(|v| v.max(0.0).sqrt()).collect()
    }
}

/// Direction and distance of a place, for ears at `ear` looking along `look`.
pub fn heard(at: P3, ear: P3, look: P3) -> (f64, f64, f64) {
    let d = [at[0] - ear[0], at[1] - ear[1], at[2] - ear[2]];
    let r = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if r < 1e-6 { return (0.0, 0.0, 0.0); }
    let l = (look[0] * look[0] + look[2] * look[2]).sqrt();
    let f = if l < 1e-6 { [0.0, -1.0] } else { [look[0] / l, look[2] / l] };
    // Ahead and to the right on the ground.
    let (ahead, right) = (d[0] * f[0] + d[2] * f[1], -d[0] * f[1] + d[2] * f[0]);
    ((-right).atan2(ahead).to_degrees(), (d[1] / r).clamp(-1.0, 1.0).asin().to_degrees(), r)
}

/// The two ears of a hard round head (Woodworth's delay, Brown and Duda's shadow): seconds the sound takes
/// longer to each ear, and how much of the treble gets there.
pub fn ears(az: f64, el: f64) -> [(f64, f64); 2] {
    const A: f64 = 0.0875 / 343.0;
    let (a, e) = (az.to_radians(), el.to_radians());
    [1.0, -1.0].map(|side| {
        let t = (a.sin() * e.cos() * side).clamp(-1.0, 1.0).acos();
        let delay = if t < PI / 2.0 { A * (1.0 - t.cos()) } else { A * (1.0 + t - PI / 2.0) };
        (delay, 1.05 + 0.95 * (t / 150f64.to_radians() * PI).cos())
    })
}

/// A sound that stays apart in the object master, with where it is over time.
pub struct Object { pub name: String, /** seconds, azimuth, elevation, distance (1 = the edge of the room) */ pub path: Vec<[f64; 4]> }

/// A BW64 file with a 5.1 bed and moving objects, for mixing stages and Atmos tools. 24 bits.
/// `bed`: 6 channels or none. Every object is one channel.
pub fn object_master(bed: &[Vec<f64>], objects: &[(Object, Vec<f64>)], rate: u32) -> Vec<u8> {
    let n = bed.iter().chain(objects.iter().map(|o| &o.1)).map(Vec::len).max().unwrap_or(0);
    let secs = n as f64 / f64::from(rate);
    let time = |s: f64| { let h = (s / 3600.0) as u32; let m = (s / 60.0) as u32 % 60; format!("{h:02}:{m:02}:{:08.5}", s - f64::from(h) * 3600.0 - f64::from(m) * 60.0) };
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    let mut x = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ebuCoreMain xmlns=\"urn:ebu:metadata-schema:ebuCore_2014\" xml:lang=\"en\"><coreMetadata><format><audioFormatExtended version=\"ITU-R_BS.2076-2\">\n");
    let ids: Vec<String> = (0..objects.len() + usize::from(!bed.is_empty())).map(|i| format!("AO_{:04X}", 0x1001 + i)).collect();
    x += &format!("<audioProgramme audioProgrammeID=\"APR_1001\" audioProgrammeName=\"Kinema\" start=\"00:00:00.00000\" end=\"{}\"><audioContentIDRef>ACO_1001</audioContentIDRef></audioProgramme>\n<audioContent audioContentID=\"ACO_1001\" audioContentName=\"Film\">{}<dialogue mixedContentKind=\"0\">2</dialogue></audioContent>\n", time(secs), ids.iter().map(|i| format!("<audioObjectIDRef>{i}</audioObjectIDRef>")).collect::<String>());
    let mut chna: Vec<(u16, String, String, String)> = Vec::new();
    let mut next = 0;
    if !bed.is_empty() {
        x += &format!("<audioObject audioObjectID=\"{}\" audioObjectName=\"Bed\" start=\"00:00:00.00000\" duration=\"{}\"><audioPackFormatIDRef>AP_00010003</audioPackFormatIDRef>", ids[0], time(secs));
        for c in 0..6 { x += &format!("<audioTrackUIDRef>ATU_{:08X}</audioTrackUIDRef>", c + 1); chna.push((c as u16 + 1, format!("ATU_{:08X}", c + 1), format!("AT_0001000{}_01", c + 1), "AP_00010003".into())); }
        x += "</audioObject>\n";
        next = 1;
    }
    for (i, (o, _)) in objects.iter().enumerate() {
        let id = 0x1001 + i;
        let track = chna.len() + 1;
        let name = esc(&o.name);
        x += &format!("<audioObject audioObjectID=\"{}\" audioObjectName=\"{name}\" start=\"00:00:00.00000\" duration=\"{}\"><audioPackFormatIDRef>AP_0003{id:04X}</audioPackFormatIDRef><audioTrackUIDRef>ATU_{track:08X}</audioTrackUIDRef></audioObject>\n", ids[next + i], time(secs));
        x += &format!("<audioPackFormat audioPackFormatID=\"AP_0003{id:04X}\" audioPackFormatName=\"{name}\" typeLabel=\"0003\" typeDefinition=\"Objects\"><audioChannelFormatIDRef>AC_0003{id:04X}</audioChannelFormatIDRef></audioPackFormat>\n<audioChannelFormat audioChannelFormatID=\"AC_0003{id:04X}\" audioChannelFormatName=\"{name}\" typeLabel=\"0003\" typeDefinition=\"Objects\">");
        for (k, p) in o.path.iter().enumerate() {
            let from = if k == 0 { 0.0 } else { p[0].min(secs) };
            let to = o.path.get(k + 1).map_or(secs, |q| q[0].min(secs));
            if to - from < 1e-5 { continue; }
            x += &format!("<audioBlockFormat audioBlockFormatID=\"AB_0003{id:04X}_{:08X}\" rtime=\"{}\" duration=\"{}\"><position coordinate=\"azimuth\">{:.2}</position><position coordinate=\"elevation\">{:.2}</position><position coordinate=\"distance\">{:.4}</position></audioBlockFormat>", k + 1, time(from), time(to - from), p[1], p[2], p[3]);
        }
        x += &format!("</audioChannelFormat>\n<audioStreamFormat audioStreamFormatID=\"AS_0003{id:04X}\" audioStreamFormatName=\"{name}\" formatLabel=\"0001\" formatDefinition=\"PCM\"><audioChannelFormatIDRef>AC_0003{id:04X}</audioChannelFormatIDRef><audioTrackFormatIDRef>AT_0003{id:04X}_01</audioTrackFormatIDRef></audioStreamFormat>\n<audioTrackFormat audioTrackFormatID=\"AT_0003{id:04X}_01\" audioTrackFormatName=\"{name}\" formatLabel=\"0001\" formatDefinition=\"PCM\"><audioStreamFormatIDRef>AS_0003{id:04X}</audioStreamFormatIDRef></audioTrackFormat>\n");
        chna.push((track as u16, format!("ATU_{track:08X}"), format!("AT_0003{id:04X}_01"), format!("AP_0003{id:04X}")));
    }
    for (_, uid, track, pack) in &chna { x += &format!("<audioTrackUID UID=\"{uid}\" sampleRate=\"{rate}\" bitDepth=\"24\"><audioTrackFormatIDRef>{track}</audioTrackFormatIDRef><audioPackFormatIDRef>{pack}</audioPackFormatIDRef></audioTrackUID>\n"); }
    x += "</audioFormatExtended></format></coreMetadata></ebuCoreMain>\n";

    let all: Vec<&Vec<f64>> = bed.iter().chain(objects.iter().map(|o| &o.1)).collect();
    let ch = all.len();
    let mut data = Vec::with_capacity(n * ch * 3);
    for i in 0..n { for c in &all { let v = (c.get(i).copied().unwrap_or(0.0) * 8_388_608.0).round().clamp(-8_388_608.0, 8_388_607.0) as i32; data.extend_from_slice(&v.to_le_bytes()[..3]); } }
    let mut out = b"RIFF\0\0\0\0WAVE".to_vec();
    let mut chunk = |id: &[u8; 4], b: &[u8]| { out.extend(id); out.extend((b.len() as u32).to_le_bytes()); out.extend(b); if b.len() % 2 == 1 { out.push(0); } };
    let mut fmt = Vec::new();
    fmt.extend(1u16.to_le_bytes()); fmt.extend((ch as u16).to_le_bytes()); fmt.extend(rate.to_le_bytes()); fmt.extend((rate * ch as u32 * 3).to_le_bytes()); fmt.extend((ch as u16 * 3).to_le_bytes()); fmt.extend(24u16.to_le_bytes());
    chunk(b"fmt ", &fmt);
    let mut c = Vec::new();
    c.extend((chna.len() as u16).to_le_bytes()); c.extend((chna.len() as u16).to_le_bytes());
    for (t, uid, track, pack) in &chna { c.extend(t.to_le_bytes()); c.extend(uid.as_bytes()); c.extend(track.as_bytes()); c.extend(pack.as_bytes()); c.push(0); }
    chunk(b"chna", &c);
    chunk(b"axml", x.as_bytes());
    chunk(b"data", &data);
    let size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_sound_comes_from_where_it_is() {
        for l in [Layout::Stereo, Layout::Five, Layout::Seven, Layout::SevenFour] {
            for az in (-180..180).step_by(7) { for el in [0.0, 30.0, 80.0] { for s in [0.0, 0.4] { let g = l.gains(f64::from(az), el, s); let p: f64 = g.iter().map(|v| v * v).sum(); assert!((p - 1.0).abs() < 1e-9, "{l:?} {az} {el}: {p}"); } } }
        }
        let g = Layout::Five.gains(0.0, 0.0, 0.0);
        assert!((g[2] - 1.0).abs() < 1e-9);
        let g = Layout::Seven.gains(-90.0, 0.0, 0.0);
        assert!((g[7] - 1.0).abs() < 1e-9, "{g:?}");
        let g = Layout::Five.gains(180.0, 0.0, 0.0);
        assert!((g[4] - g[5]).abs() < 1e-9 && g[4] > 0.7);
        let g = Layout::SevenFour.gains(45.0, 45.0, 0.0);
        assert!((g[8] - 1.0).abs() < 1e-6, "{g:?}");
        let g = Layout::Stereo.gains(70.0, 0.0, 0.0);
        assert!(g[0] > 0.99);
    }
    #[test]
    fn right_of_the_camera_is_right() {
        // The camera looks along -z; x is right.
        let (az, el, r) = heard([2.0, 0.0, 0.0], [0.0; 3], [0.0, 0.0, -1.0]);
        assert!((az + 90.0).abs() < 1e-9 && el.abs() < 1e-9 && (r - 2.0).abs() < 1e-9, "{az}");
        let (az, el, _) = heard([0.0, 1.0, -1.0], [0.0; 3], [0.0, 0.0, -1.0]);
        assert!(az.abs() < 1e-9 && (el - 45.0).abs() < 1e-9);
        // Looking along +x, what was on the right is ahead.
        assert!(heard([2.0, 0.0, 0.0], [0.0; 3], [1.0, 0.0, 0.0]).0.abs() < 1e-9);
        let [l, r] = ears(90.0, 0.0);
        assert!(l.0 < 1e-9 && (r.0 - 0.000656).abs() < 2e-5 && l.1 > 1.9 && r.1 < 0.3, "{l:?} {r:?}");
    }
}
