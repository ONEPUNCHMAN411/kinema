//! Writes a test MP4 with sound from raw f32 PCM: `av_probe <pcm.f32> <channels> <rate> <out.mp4>`.
//! Used to compare our FLAC track against an independent decoder.
use kinema_encode::{open, AudioSpec, Backend, VideoSpec};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pcm: Vec<f32> = std::fs::read(&a[1]).expect("pcm").as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let (channels, rate): (u16, u32) = (a[2].parse().expect("channels"), a[3].parse().expect("rate"));
    let frames = pcm.len() as f64 / f64::from(channels) / f64::from(rate) * 24.0;
    let video = VideoSpec { width: 64, height: 48, fps: (24, 1), bitrate_kbps: 0 , format: Default::default()};
    let audio = AudioSpec { sample_rate: rate, channels, bitrate_kbps: 0 };
    let mut s = open(a[4].as_ref(), &video, Some(&audio), Backend::Av1).expect("open");
    for f in 0..frames.ceil() as u32 {
        s.video_frame(&vec![(f * 5) as u8; 64 * 48 * 4]).expect("frame");
    }
    s.audio(&pcm).expect("audio");
    println!("{:?}", s.finish().expect("finish"));
}
