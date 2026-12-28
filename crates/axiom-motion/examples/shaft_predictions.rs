//! Predict the two bench experiments without reading their outcome columns.
use axiom_motion::mechanics::{elastic_withdrawal_n, radial_gap_mm, spur_gap_mm};
use serde_json::json;

fn main() -> Result<(), String> {
    let mut gears = vec![];
    for cd in [132.210, 132.150, 132.090, 132.040] {
        let gap = spur_gap_mm(132., cd, 20.)?;
        // Equal tooth counts, so each operating pitch radius is cd/2.
        gears.push(
            json!({"center_mm":cd,"backlash_um":1000.*gap,"angle_deg":(gap/(cd/2.)).to_degrees()}),
        );
    }
    let pin = [8.017 / 2.; 2];
    let bore = [8.005 / 2.; 2];
    let central = radial_gap_mm(pin, bore, 0., 0.)?[0];
    let bounds = radial_gap_mm(pin, bore, 0.0013, 0.0011)?;
    let force = |gap| elastic_withdrawal_n(gap, 8., 20., 15., 200000., 0.1);
    println!("{}",serde_json::to_string_pretty(&json!({
        "gears":gears,
        "press_fit":{"radial_gap_mm":central,"radial_sensitivity_mm":bounds,
            "withdrawal_n":force(central)?,"sensitivity_n":[force(bounds[1])?,force(bounds[0])?]}
    })).unwrap());
    Ok(())
}
