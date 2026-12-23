//! A dam breaking in a real tank, against its gauges: MARIN's 3.22 x 1 x 1 m tank with a box in the way (Kleefsman and others 2005;
//! SPHERIC test 2, https://www.spheric-sph.org/tests/test-02). The published sheet has the names H1 and H3 swapped: its "H1" is wet at 0.22 s,
//! which only the gauge nearest the water can be.
use kinema_sim::liquid::{Liquid, LiquidSim};

/// Metres of water every 0.2 s, at 0.496, 0.992, 1.488 and 2.638 m along the tank.
const MEASURED: [[f32; 30]; 4] = [
    [0.000, 0.001, 0.001, 0.002, 0.137, 0.197, 0.307, 0.392, 0.298, 0.290, 0.294, 0.322, 0.302, 0.241, 0.229, 0.223, 0.209, 0.202, 0.169, 0.162, 0.156, 0.157, 0.142, 0.134, 0.172, 0.182, 0.179, 0.219, 0.286, 0.309],
    [0.001, 0.046, 0.120, 0.148, 0.180, 0.196, 0.200, 0.253, 0.332, 0.286, 0.293, 0.305, 0.262, 0.227, 0.203, 0.196, 0.204, 0.198, 0.170, 0.137, 0.157, 0.151, 0.149, 0.252, 0.250, 0.225, 0.213, 0.219, 0.225, 0.214],
    [0.012, 0.099, 0.114, 0.136, 0.155, 0.157, 0.150, 0.138, 0.125, 0.145, 0.292, 0.248, 0.250, 0.240, 0.236, 0.212, 0.194, 0.178, 0.169, 0.174, 0.168, 0.199, 0.260, 0.238, 0.205, 0.211, 0.216, 0.222, 0.205, 0.185],
    [0.512, 0.459, 0.395, 0.332, 0.279, 0.233, 0.197, 0.170, 0.148, 0.130, 0.119, 0.108, 0.112, 0.212, 0.202, 0.208, 0.204, 0.226, 0.387, 0.332, 0.265, 0.252, 0.268, 0.266, 0.233, 0.217, 0.222, 0.211, 0.191, 0.186],
];

#[test]
fn a_dam_breaks_as_it_did_in_the_tank() {
    let cell = 0.05f32;
    let spec: Liquid = serde_json::from_str(&format!(r#"{{"low":[0,0,0],"size":[3.22,1.0,1.0],"cell":{cell},"foam":0,"open":["y+"],"fill":[{{"shape":{{"form":{{"box":{{"half":[0.614,0.275,0.5]}}}},"at":[2.606,0.275,0.5]}}}}],"solids":[{{"form":{{"box":{{"half":[0.0805,0.0805,0.2015]}}}},"at":[0.744,0.0805,0.5]}}]}}"#)).expect("a tank");
    let mut s = LiquidSim::new(spec).expect("a tank");
    let (w, drop) = (0.06f32, (cell / 2.0).powi(3));
    let mut off = [0.0f32; 4];
    let mut first = [9.0f32; 4];
    for i in 0..30 {
        for half in [0.1, 0.2] {
            let t = i as f32 * 0.2 + half;
            s.advance(t);
            let p = s.points();
            for (k, x) in [0.496f32, 0.992, 1.488, 2.638].into_iter().enumerate() {
                let h = p.iter().filter(|q| (q[0] - x).abs() < w && (q[2] - 0.5).abs() < w).count() as f32 * drop / (4.0 * w * w);
                if h > 0.02 { first[k] = first[k].min(t); }
                if half == 0.2 { off[k] += (h - MEASURED[k][i]).powi(2) / 30.0; }
            }
        }
    }
    let off = off.map(f32::sqrt);
    println!("off by {off:.3?} m on average; first wet at {first:.2?} s, measured 0.92, 0.37, 0.22");
    assert!(off.iter().all(|e| *e < 0.06), "{off:?}");
    for (f, m) in first.into_iter().zip([0.92, 0.37, 0.22]) { assert!((f - m).abs() < 0.17, "{f} s, measured {m}"); }
}
