//! Times the parts of a run: cargo run --release --example spec -- <spec.json> <seconds>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    for k in kinema_sim::BAKE { v.as_object_mut().unwrap().remove(k); }
    let mut s = kinema_sim::liquid::LiquidSim::new(serde_json::from_value(v).unwrap()).unwrap();
    let end: f32 = a[2].parse().unwrap();
    let (mut run, mut skin, mut pack, mut n) = (0.0, 0.0, 0.0, 0);
    use kinema_sim::Sim;
    while s.t < end {
        let t = std::time::Instant::now(); let to = s.t + 1.0 / 24.0; Sim::advance(&mut s, to); run += t.elapsed().as_secs_f64();
        let t = std::time::Instant::now(); let f = s.frame(); skin += t.elapsed().as_secs_f64();
        let t = std::time::Instant::now(); let b = f.packed(); pack += t.elapsed().as_secs_f64(); n += 1;
        if n % 6 == 0 { println!("t {:.2} steps {} drops {} flecks {} bytes {}", s.t, s.steps, s.count(), s.flecks.len(), b.len()); }
    }
    let k = 1000.0 / n as f64;
    println!("a frame: run {:.0} ms, skin {:.0} ms, pack {:.0} ms; of a step: {:?} ms", run * k, skin * k, pack * k, s.clock.iter().map(|v| (v * 1000.0 / s.steps as f64).round()).collect::<Vec<_>>());
}
