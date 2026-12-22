use kinema_sim::liquid::LiquidSim;
fn main() {
    let cell: f32 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(0.03);
    let j = format!(r#"{{"low":[0,0,0],"size":[2.4,1.2,1.2],"cell":{cell},"fill":[{{"shape":{{"form":{{"box":{{"half":[0.4,0.4,0.6]}}}},"at":[0.4,0.4,0.6]}}}}]}}"#);
    let mut s = LiquidSim::new(serde_json::from_str(&j).unwrap()).unwrap();
    let t = std::time::Instant::now();
    s.advance(0.5);
    let a = t.elapsed().as_secs_f64();
    let n = s.count();
    let t = std::time::Instant::now();
    let m = s.surface();
    println!("cell {cell}: {n} drops, {} steps, {:.1} ms a step, {} flecks; skin {} points in {:.0} ms; {:?}", s.steps, a * 1000.0 / s.steps as f64, s.flecks.len(), m.points.len(), t.elapsed().as_secs_f64() * 1000.0, s.clock.iter().map(|v| (v * 1000.0 / s.steps as f64 * 10.0).round() / 10.0).collect::<Vec<_>>());
}
