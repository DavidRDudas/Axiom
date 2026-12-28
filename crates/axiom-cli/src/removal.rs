use super::{error, read_limited};
use axiom_motion::removal::Removal;
use serde_json::{Value, json};

pub const SPEC: &str = "axiom removal REQUEST.json [--json]
Choose contact.fit (unconditioned manufacture request) or contact.compression
(free_mm, bore_mm, length_mm, static_friction and curve of [compression fraction, pressure MPa]).
Optional references has 3–128 independent [total normal N, removal N] coupon pairs.
reference_weight from 0 to 1 blends nominal friction toward their median ratio in log space.
See examples/removal.json. Sensitivity is conditional. Experimental estimate only.";

pub fn run(args: &[String]) -> Result<(Value, String, bool), Value> {
    let [file] = args else {
        return Err(error("ARGUMENT", SPEC));
    };
    let request: Removal =
        serde_json::from_str(&read_limited(file, 65536)?).map_err(|e| error("REMOVAL_INPUT", e))?;
    let prediction = request.predict().map_err(|e| error("REMOVAL", e))?;
    let report =
        json!({"status":"estimate","approval":false,"request":request,"prediction":prediction});
    let text = report.to_string();
    Ok((report, text, true))
}
