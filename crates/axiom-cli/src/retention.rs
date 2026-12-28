use super::{error, read_limited};
use axiom_motion::retention::{AxialLaw, Retention};
use serde::Deserialize;
use serde_json::{Value, json};

pub const SPEC: &str = "axiom retention REQUEST.json [--json]
REQUEST contains fit (see examples/retention.json). Use a solid shaft and concentric hub
of the same isotropic material. Fixed nominal diameter_mm and outer_mm, length_mm through
max_length_mm. Diametral interference_um and combined plus/minus tolerance_um, shaft_rz_um,
hub_rz_um, modulus_mpa, poisson, yield_mpa, friction [min,max], axial_n, torque_nm, factor,
span_mm and play_deg. Optional axial_references_um_n is two [interference_um,force_n] pairs
measured on identical geometry with the same surface preparation, process and test method.
This separate axial-only estimate never sizes a joint. Flags and length proposals are
advisory only. Successful computation returns 0 even with risk flags. Errors return 2.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    fit: Retention,
    axial_references_um_n: Option<[[f64; 2]; 2]>,
}

pub fn run(args: &[String]) -> Result<(Value, String, bool), Value> {
    let [file] = args else {
        return Err(error("ARGUMENT", SPEC));
    };
    let text = read_limited(file, 65536)?;
    let request: Request = serde_json::from_str(&text).map_err(|e| error("RETENTION_INPUT", e))?;
    let fit = request.fit;
    let estimate = fit.estimate().map_err(|e| error("RETENTION", e))?;
    let mut report = json!({"status":"estimate","approval":false,"fit":fit,"estimate":estimate});
    if let Some(reference) = request.axial_references_um_n {
        let law = AxialLaw::calibrate(reference).map_err(|e| error("CALIBRATION", e))?;
        let (force, extrapolated) = law
            .predict(fit.interference_um)
            .map_err(|e| error("CALIBRATION", e))?;
        report["axial_only"] = json!({"references_um_n":reference,"law":law,"extrapolated":extrapolated,"force_n":force});
    }
    Ok((report.clone(), report.to_string(), true))
}
