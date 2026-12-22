//! Times a gas run and prints its speed: cargo run --release --example gastime -- <spec.json> <seconds>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    for k in kinema_sim::BAKE { v.as_object_mut().unwrap().remove(k); }
    let mut s = kinema_sim::gas::GasSim::new(serde_json::from_value(v).unwrap()).unwrap();
    use kinema_sim::Sim;
    let end: f32 = a[2].parse().unwrap(); let mut i = 0;
    while s.t < end {
        let n = s.steps; let t = std::time::Instant::now(); let to = s.t + 1.0 / 24.0; Sim::advance(&mut s, to); let r = t.elapsed().as_secs_f64();
        i += 1; if i % 4 == 0 || i < 4 { println!("t {:.2} {} steps {:.2} s, fastest {:.1} m/s, cycles {}, {} hot {:?}", s.t, s.steps - n, r, s.fast, s.cycles(), s.size(), s.totals().map(|v| v.round())); }
    }
    println!("{:?}", s.clock.iter().map(|v| (v * 1000.0 / s.steps as f64).round()).collect::<Vec<_>>());
}
