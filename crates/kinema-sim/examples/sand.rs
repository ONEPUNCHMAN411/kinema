//! Spread of a sand column against measurements (Lube et al. 2004): sand -- <cell> <angle> <floor friction>
fn main() {
    let a: Vec<f32> = std::env::args().skip(1).filter_map(|v| v.parse().ok()).collect();
    let j = format!(r#"{{"low":[-0.5,0,-0.5],"size":[1,0.4,1],"cell":{},"friction":{},"heaps":[{{"kind":"sand","hold":{},"shape":{{"form":{{"cylinder":{{"r":0.12,"half":0.06}}}},"at":[0,0.06,0]}}}}]}}"#, a[0], a[2], a[1]);
    let mut s = kinema_sim::grains::GrainSim::new(serde_json::from_str(&j).unwrap()).unwrap();
    let t = std::time::Instant::now(); s.advance(0.9);
    let p = s.points(); let mut r: Vec<f32> = p.iter().map(|p| p[0].hypot(p[2]) / 0.12).collect(); r.sort_by(f32::total_cmp);
    println!("cell {} angle {} floor {}: 98% within {:.2}, all but 0.2% {:.2}, high {:.3} of 0.12, {:.0} s", a[0], a[1], a[2], r[r.len() * 98 / 100], r[r.len() * 998 / 1000], p.iter().map(|p| p[1]).fold(0.0, f32::max), t.elapsed().as_secs_f32());
}
