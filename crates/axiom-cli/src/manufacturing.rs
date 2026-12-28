use super::{error, read_limited};
use axiom_motion::manufacturing::Process;
use serde_json::{Value, json};

pub const SPEC: &str = "axiom manufacture REQUEST.json [--json]
See examples/manufacture.json. Dimensions in mm, diametral taper in µm from entrance to far end.
bore_min_mm and bore_max_mm are mid-plane principal diameters. Use inner_mm=0 for solid shafts.
method press or shrink, elastic shaft and hub, optional empirical pressure_cap_mpa.
Ra in µm decays toward floor_ra_um over flatten_mm of sliding. loss_factor converts Ra loss
to diametral relief. Friction approaches friction_run_in over run_in_mm of sliding.
Dwell multiplies static friction and relaxes pressure using log(1 + dwell_hours) and p/100 MPa.
8–64 slices, 16–128 sectors (multiple of four). Each of 1–16 cycles installs, waits and withdraws.
Optional measured_press_n conditions a separate release estimate in that cycle only.
Optional deformation sets seating_um (use loss_factor=0), ovality_fraction, recoverable_fraction,
recovery_time_hours and unloaded_hours after each cycle. Fractions are in [0,1].
Optional age_curve has hours and 3–128 ordered points [net seated overlap µm, aged force N]
from other matched fits. Separate estimate only. No time extrapolation or partial contact.
Optional reference_peaks_n takes 3–128 [modeled, measured] N pairs from other first insertions
for a separate linear fixture estimate. Extrapolations are flagged. Never include the target.
Advisory sampled fit model. See docs/algorithms/manufacturing.md for assumptions and limits.";

pub fn run(args: &[String]) -> Result<(Value, String, bool), Value> {
    let [file] = args else {
        return Err(error("ARGUMENT", SPEC));
    };
    let request: Process = serde_json::from_str(&read_limited(file, 65536)?)
        .map_err(|e| error("MANUFACTURE_INPUT", e))?;
    let prediction = request.predict().map_err(|e| error("MANUFACTURE", e))?;
    let report =
        json!({"status":"estimate","approval":false,"request":request,"prediction":prediction});
    let text = report.to_string();
    Ok((report, text, true))
}
