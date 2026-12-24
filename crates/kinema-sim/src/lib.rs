//! Kinema's simulation core. The same code runs on all cores for a bake (`kin sim`) and as WebAssembly in
//! the page for previews, and gives the same result to the bit whatever the number of cores.

pub mod bvh;
pub mod cache;
pub mod gas;
pub mod grains;
pub mod grid;
pub mod guide;
pub mod liquid;
pub mod page;
pub mod par;
pub mod shapes;
pub mod surface;

use serde_json::Value;

/// Goes up when a change to the solvers changes results, so old caches are made again.
pub const ROUND: u32 = 5;

/// Anything that moves forward in time and can say how it looks.
pub trait Sim {
    /// Go to a time in seconds; never backwards.
    fn advance(&mut self, to: f32);
    fn frame(&self) -> cache::Frame;
    /// How big it is, in words an agent can judge a run by.
    fn size(&self) -> Value;
}

/// The kinds of simulation `open` knows.
pub const KINDS: [&str; 3] = ["liquid", "gas", "grains"];

/// Fields of a spec that belong to the bake, not to the simulation.
pub const BAKE: [&str; 6] = ["kind", "fps", "seconds", "warm", "note", "retime"];

/// Start a simulation from its description: `{"kind": "liquid", ...}`.
pub fn open(spec: &Value) -> Result<Box<dyn Sim>, String> {
    let o = spec.as_object().ok_or("a simulation is a JSON object with a `kind`")?;
    let kind = o.get("kind").and_then(Value::as_str).ok_or(format!("`kind` is missing; use one of: {}", KINDS.join(", ")))?;
    let mut rest = o.clone();
    for k in BAKE { rest.remove(k); }
    let rest = Value::Object(rest);
    match kind {
        "liquid" => Ok(Box::new(liquid::LiquidSim::new(serde_json::from_value(rest).map_err(|e| e.to_string())?)?)),
        "gas" => Ok(Box::new(gas::GasSim::new(serde_json::from_value(rest).map_err(|e| e.to_string())?)?)),
        "grains" => Ok(Box::new(grains::GrainSim::new(serde_json::from_value(rest).map_err(|e| e.to_string())?)?)),
        k => Err(format!("no simulation kind \"{k}\"; use one of: {}", KINDS.join(", "))),
    }
}
