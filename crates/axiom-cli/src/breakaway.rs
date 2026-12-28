use super::{error, read_limited};
use axiom_motion::breakaway::Breakaway;
use serde_json::{Value, json};

pub const SPEC: &str = "axiom breakaway REQUEST.json [--json]
See examples/breakaway.json. Full axial slip estimate for a solid shaft and open hub.
diameter_mm, outer_mm, length_mm, effective_um (net diametral overlap after smoothing),
friction (static), shaft and hub (modulus_mpa, poisson, optional yield_mpa),
loading (push or pull), support (same_end or opposite_end relative to the applied shaft load).
Optional ranges has effective_um and friction, each [low, high] containing the nominal input.
Only force_range_n uses these ranges. Stress flags and pressure profiles are nominal.
The profile starts at the free shaft end. Section forces use tension positive.
Advisory only. No torque, end effects, post-yield response or first local slip prediction.";

pub fn run(args: &[String]) -> Result<(Value, String, bool), Value> {
    let [file] = args else {
        return Err(error("ARGUMENT", SPEC));
    };
    let input = read_limited(file, 65536)?;
    let request: Breakaway =
        serde_json::from_str(&input).map_err(|e| error("BREAKAWAY_INPUT", e))?;
    let prediction = request.predict().map_err(|e| error("BREAKAWAY", e))?;
    let report =
        json!({"status":"estimate","approval":false,"request":request,"prediction":prediction});
    let text = report.to_string();
    Ok((report, text, true))
}
