//! Read calibration and prediction inputs only. No test results in this process.
use axiom_motion::{mechanics::elastic_withdrawal_n, retention::AxialLaw};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct Experiment {
    diameter_mm: f64,
    outer_mm: f64,
    length_mm: f64,
    modulus_mpa: f64,
    friction: f64,
    calibration_um_n: [[f64; 2]; 2],
    test_um: Vec<f64>,
}

fn main() -> Result<(), String> {
    let path = std::env::args()
        .nth(1)
        .ok_or("expected experimental inputs")?;
    let data = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let e: Experiment = serde_json::from_str(&data).map_err(|e| e.to_string())?;
    let law = AxialLaw::calibrate(e.calibration_um_n)?;
    let force = |u, mu| {
        elastic_withdrawal_n(
            -0.0005 * u,
            e.diameter_mm,
            e.outer_mm,
            e.length_mm,
            e.modulus_mpa,
            mu,
        )
    };
    let [[x, a], [y, b]] = e.calibration_um_n;
    let fitted_mu = 0.5 * (a / force(x, 1.)? + b / force(y, 1.)?);
    let mut predictions = Vec::new();
    for u in e.test_um {
        let (power_n, extrapolated) = law.predict(u)?;
        predictions.push(json!({"um":u,"power_n":power_n,"extrapolated":extrapolated,
            "constant_n":force(u,fitted_mu)?,"baseline_n":force(u,e.friction)?}));
    }
    println!(
        "{}",
        serde_json::to_string_pretty(
            &json!({"law":law,"fitted_mu":fitted_mu,"predictions":predictions})
        )
        .unwrap()
    );
    Ok(())
}
