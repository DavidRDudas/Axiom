use super::{error, read_limited};
use axiom_motion::calibration::Calibration;
use serde_json::{Value, json};

pub const SPEC: &str = "axiom calibrate REQUEST.json [--json]
Estimate release conditional on a measured radial reading, at one test condition.
sensor is split_n, normal_n, {pressure_mpa:{bore_mm,length_mm}} or
{hoop_microstrain:{bore_mm,length_mm,outer_mm,modulus_mpa}} for an elastic open sleeve.
Supply a target {id,radial} and 3–128 independent references {id,radial,release_n}.
Optional absolute reading errors radial_error (sensor units) and release_error_n.
Bounds cover supplied reading errors only. See examples/calibrate.json.";

pub fn run(args: &[String]) -> Result<(Value, String, bool), Value> {
    let [file] = args else {
        return Err(error("ARGUMENT", SPEC));
    };
    let request: Calibration = serde_json::from_str(&read_limited(file, 65536)?)
        .map_err(|e| error("CALIBRATION_INPUT", e))?;
    let prediction = request.predict().map_err(|e| error("CALIBRATION", e))?;
    let report =
        json!({"status":"estimate","approval":false,"request":request,"prediction":prediction});
    let text = report.to_string();
    Ok((report, text, true))
}
