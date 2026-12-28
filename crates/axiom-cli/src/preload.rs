use super::{error, read_limited};
use axiom_motion::preload::Forecast;
use serde_json::{Value, json};

pub const SPEC: &str = "axiom preload REQUEST.json [--json]
Same-product group mean pretension from a different lot of twist-off fasteners.
Use assembly, reference_lot, target_lot, procedure (snug_steel or skidmore),
history of 3 to 128 [outdoor exposure weeks, mean kN] points from week zero,
and weeks to predict within that range. Optional other_lots has up to 15 {id,history} objects
on the same exposure grid for equal log-weight pooling. See examples/preload.json.";

pub fn run(args: &[String]) -> Result<(Value, String, bool), Value> {
    let [file] = args else {
        return Err(error("ARGUMENT", SPEC));
    };
    let request: Forecast =
        serde_json::from_str(&read_limited(file, 65536)?).map_err(|e| error("PRELOAD_INPUT", e))?;
    let prediction = request.predict().map_err(|e| error("PRELOAD", e))?;
    let report =
        json!({"status":"estimate","approval":false,"request":request,"prediction":prediction});
    let text = report.to_string();
    Ok((report, text, true))
}
