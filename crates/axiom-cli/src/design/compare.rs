//! Fixed-dimension measurements. Only the separate calibration command fits corrections.
//! The bench may have different stock from the generator.
use super::*;
use axiom_motion::drive::tolerance::indicator_mm;
use axiom_motion::drive::transmission::{Rig, Transmission, calibrate};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Family {
    SliderCrank,
    ScotchYoke,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Measurements {
    family: Family,
    crank_mm: f64,
    rod_mm: Option<f64>,
    #[serde(default)]
    crank_tolerance_mm: f64,
    #[serde(default)]
    rod_tolerance_mm: f64,
    #[serde(default)]
    angle_error_deg: f64,
    #[serde(default)]
    readout_error_mm: f64,
    #[serde(default, deserialize_with = "transmission")]
    transmission: Option<Transmission>,
    readings: Vec<[f64; 2]>,
}
fn transmission<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Transmission>, D::Error> {
    Transmission::deserialize(d).map(Some)
}
fn score(data: Measurements) -> Result<Value, String> {
    let crank = data.crank_mm;
    let rod = data.rod_mm;
    let dr = data.crank_tolerance_mm;
    let dl = data.rod_tolerance_mm;
    let da = data.angle_error_deg;
    let dx = data.readout_error_mm;
    if matches!(data.family, Family::SliderCrank) != rod.is_some()
        || rod.is_none() && dl != 0.
        || !(1..=4096).contains(&data.readings.len())
        || !(0.0..=180.).contains(&da)
        || ![dr, dl, dx].iter().all(|x| (0.0..=10000.).contains(x))
    {
        return Err("expected a matching family, valid uncertainty ranges and 1..4096 [angle_deg,travel_mm] readings".into());
    }
    let predict = |r, l, t| {
        indicator_mm(r, l, t)
            .ok_or("expected positive pitches and a rod longer than the crank throughout the range")
    };
    let rig = Rig {
        crank_mm: crank,
        rod_mm: rod,
    };
    let mut stroke = 2. * crank;
    let path = if let Some(m) = data.transmission {
        let pad = rig.uncertainty_mm(m, dr, dl, da)? + dx;
        let angles = data.readings.iter().map(|p| p[0]).collect::<Vec<_>>();
        let history = rig.trace(m, &angles)?;
        if let Some(l) = rod {
            let reach = |r: f64| ((r - m.guide_offset_mm) * (r + m.guide_offset_mm)).sqrt();
            stroke = reach(l + crank) - reach(l - crank);
        }
        stroke -= 2. * m.half_band_mm();
        Some((history, pad))
    } else {
        None
    };
    let mut rows = vec![];
    let (mut sum, mut absolute, mut square, mut worst, mut covered) = (0., 0., 0., 0_f64, 0);
    for &[angle, x] in &data.readings {
        if !(-36000.0..=36000.).contains(&angle) || !(-100000.0..=100000.).contains(&x) {
            return Err("angle or indicator reading out of bounds".into());
        }
        let t = angle.rem_euclid(360.);
        let t = t.min(360. - t);
        let ideal = predict(crank, rod, t)?;
        // Displacement is monotone on the folded half turn. Clip at a
        // reversal instead of testing just the two endpoints of the angle.
        let (nominal, low, high) = if let Some((trace, pad)) = &path {
            let value = trace[rows.len()].predicted_mm;
            (value, value - pad, value + pad)
        } else {
            (
                ideal,
                predict(crank - dr, rod.map(|l| l + dl), (t - da).max(0.))? - dx,
                predict(crank + dr, rod.map(|l| l - dl), (t + da).min(180.))? + dx,
            )
        };
        let e = x - nominal;
        let inside = x >= low - 1e-10 && x <= high + 1e-10;
        covered += usize::from(inside);
        sum += e;
        absolute += e.abs();
        square += e * e;
        worst = worst.max(e.abs());
        let mut row = json!({"angle_deg":angle,"measured_mm":x,"predicted_mm":nominal,
            "measured_minus_predicted_mm":e,"range_mm":[low,high],"inside":inside});
        if let Some((trace, _)) = &path {
            let p = trace[rows.len()];
            row["ideal_mm"] = json!(ideal);
            row["input_mm"] = json!(p.input_mm);
            row["spring_force_n"] = json!(p.spring_force_n);
        }
        rows.push(row);
    }
    let n = rows.len() as f64;
    let mut report = json!({"status":"compared","command":"design --compare","family":data.family,"crank_mm":crank,
        "rod_mm":rod,"crank_tolerance_mm":dr,"rod_tolerance_mm":dl,"angle_error_deg":da,"readout_error_mm":dx,
        "origin":"outer_dead_centre","fitted_parameters":0,"count":rows.len(),"covered":covered,
        "mae_mm":absolute/n,"rmse_mm":(square/n).sqrt(),"bias_mm":sum/n,
        "worst_abs_mm":worst,"predicted_stroke_mm":stroke,"rows":rows});
    if let Some(m) = data.transmission {
        report["transmission"] = json!(m);
        report["effective_lost_travel_mm"] = json!(2. * m.half_band_mm());
        report["initialization"] = json!("one previous turn in first direction");
        report["coverage_method"] = json!("uniform full-path sensitivity bound");
    }
    Ok(report)
}
pub(super) fn fit(file: &str) -> Result<(Value, String, bool), Value> {
    let data: Measurements = serde_json::from_str(&read_limited(file, 256 * 1024)?)
        .map_err(|e| error("MEASUREMENTS", e.to_string()))?;
    if data.transmission.is_some() {
        return Err(error("MEASUREMENTS", "omit transmission when calibrating"));
    }
    let rig = Rig {
        crank_mm: data.crank_mm,
        rod_mm: data.rod_mm,
    };
    let readings = data.readings.clone();
    let baseline = score(data).map_err(|e| error("MEASUREMENTS", e))?;
    let fits = calibrate(rig, &readings).map_err(|e| error("MEASUREMENTS", e))?;
    let report = json!({"command":"design --calibrate","status":"calibrated","training_count":baseline["count"],
        "ideal_training_rmse_mm":baseline["rmse_mm"],"fits":fits,
        "search":{"angle_zero_deg":[-2.,2.,0.1],"guide_offset_mm":if rig.rod_mm.is_some(){[-3.,3.,0.5]}else{[0.,0.,0.]},
            "effective_play_mm":[0.,2.,0.1],"datum_limits_mm":[-1.,1.]},
        "scope":"training residuals only, fixed pitches, effective lost travel combines clearance and frictional compliance"});
    let text = serde_json::to_string_pretty(&report).map_err(|e| error("JSON", e.to_string()))?;
    Ok((report, text, true))
}
pub(super) fn run(file: &str) -> Result<(Value, String, bool), Value> {
    let data = serde_json::from_str(&read_limited(file, 256 * 1024)?)
        .map_err(|e| error("MEASUREMENTS", e.to_string()))?;
    let result = score(data).map_err(|e| error("MEASUREMENTS", e))?;
    let text = format!(
        "Compared {} readings. MAE {} mm, RMSE {} mm, {} within declared ranges.",
        result["count"], result["mae_mm"], result["rmse_mm"], result["covered"]
    );
    Ok((result, text, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folded_angle_ranges_include_dead_centres() {
        let mut input = json!({"family":"scotch_yoke","crank_mm":40.,"crank_tolerance_mm":0.25,"angle_error_deg":2.,"readings":[[359.,0.],[181.,80.5],[-90.,40.]]});
        let evaluate = |input: &Value| score(serde_json::from_value(input.clone()).unwrap());
        let result = evaluate(&input).unwrap();
        assert_eq!(result["covered"], 3);
        assert_eq!(result["rows"][0]["range_mm"][0], 0.);
        assert_eq!(result["rows"][1]["range_mm"][1], 80.5);
        input["family"] = json!("slider_crank");
        assert!(evaluate(&input).is_err());
        input["rod_mm"] = json!(40.1);
        assert!(evaluate(&input).is_err());
        input["rod_mm"] = json!(160.);
        input["readings"] = json!([]);
        assert!(evaluate(&input).is_err());
    }
    #[test]
    fn observed_values_never_change_predictions() {
        let mut doc: Value = serde_json::from_str(include_str!(
            "../../../../benchmarks/motion/measurements/digital.json"
        ))
        .unwrap();
        let first = score(serde_json::from_value(doc.clone()).unwrap()).unwrap();
        assert_eq!(first["count"], 13);
        assert_eq!(first["predicted_stroke_mm"], 104.);
        doc["transmission"] = json!({"play_mm":1.,"angle_zero_deg":0.8,"guide_offset_mm":1.5});
        let first = score(serde_json::from_value(doc.clone()).unwrap()).unwrap();
        assert_eq!(first["effective_lost_travel_mm"], 1.);
        assert!(first["predicted_stroke_mm"].as_f64().unwrap() < 103.1);
        doc["readings"][6][1] = json!(79.);
        let other = score(serde_json::from_value(doc).unwrap()).unwrap();
        assert_ne!(first["mae_mm"], other["mae_mm"]);
        for i in 0..13 {
            assert_eq!(
                first["rows"][i]["predicted_mm"],
                other["rows"][i]["predicted_mm"]
            );
        }
    }
}
