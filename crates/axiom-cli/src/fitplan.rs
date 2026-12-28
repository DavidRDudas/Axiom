use super::{error, read_limited};
use axiom_motion::fitplan::Plan;
use serde_json::{Value, json};

pub const SPEC: &str = "axiom fitplan REQUEST.json [--json]
Pre-manufacture prediction for a solid shaft and open hub. See examples/fitplan.json.
Diameter and engagement in mm, gross diametral overlap and combined half tolerance in um.
Specify a friction interval or prior independent [net overlap um, axial N] pairs.
Optional search requires both yield stresses. Up to 4096 grid points, shortest feasible
engagement first, then greatest minimum force margin, then smallest overlap.
Selected source shows separated, undeformed blanks. No safety approval.";

pub fn run(args: &[String]) -> Result<(Value, String, bool), Value> {
    let [file] = args else {
        return Err(error("ARGUMENT", SPEC));
    };
    let request: Plan =
        serde_json::from_str(&read_limited(file, 65536)?).map_err(|e| error("FITPLAN_INPUT", e))?;
    let prediction = request.run().map_err(|e| error("FITPLAN", e))?;
    let source=prediction.selected.as_ref().map(|p|{
        let bore=request.diameter_mm;
        let outer=request.outer_mm;
        let overlap=p.overlap_um;
        let length=p.length_mm;
        format!("# Unloaded blanks, 5 mm axial gap. Re-run fitplan after edits.\nparam bore = {bore}mm\nparam outside = {outer}mm\nparam engagement = {length}mm\nparam interference = {}mm\nparam seat = bore/2\nparam radius = (bore+interference)/2\nhub = revolve(128,seat,0,outside/2,0,outside/2,engagement,seat,engagement)\nshaft = revolve(128,0,0,radius,0,radius,engagement,0,engagement) | translate(0,engagement+5mm,0)\nemit(hub,shaft)\n",overlap/1000.)
    });
    let status = if source.is_some() {
        "candidate"
    } else if request.search.is_some() {
        "infeasible"
    } else {
        "estimate"
    };
    let report = json!({"status":status,"approval":false,"request":request,"prediction":prediction,"source":source});
    let text = report.to_string();
    Ok((report, text, true))
}
