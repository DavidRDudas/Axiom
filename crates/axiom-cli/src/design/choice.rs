//! Compare two centred families under independent load and moving-mass ranges.
use super::*;
use serde::{Deserialize, Serialize};
mod factory;
use factory::Tolerances;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Objective {
    Width,
    Height,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    stroke_mm: f64,
    speed_rpm: f64,
    resistance_n: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    guide_friction_n: f64,
    slider_kg: f64,
    #[serde(default)]
    drag_ns_m: f64,
    variation_pct: f64,
    max_torque_nm: f64,
    max_side_n: f64,
    max_guide_moment_nm: f64,
    max_width_mm: f64,
    max_height_mm: f64,
    objective: Objective,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "factory::required_object"
    )]
    tolerances: Option<Tolerances>,
}
const PREFIX: &str = "design a reciprocating drive with ";
fn is_zero(v: &f64) -> bool {
    *v == 0.
}

pub(super) fn matches(text: &str) -> bool {
    if text.trim_start().starts_with('{') {
        return serde_json::from_str::<Value>(text).is_ok_and(|v| v.get("objective").is_some());
    }
    brief::normalize(text).starts_with(PREFIX)
}
fn parse(text: &str) -> Result<Request, String> {
    let q: Request = if text.trim_start().starts_with('{') {
        serde_json::from_str(text).map_err(|e| e.to_string())?
    } else {
        let s = brief::normalize(text);
        let (body,goal)=s.strip_prefix(PREFIX).and_then(|s|s.split_once(". minimize ")).ok_or("expected a reciprocating drive brief ending in 'Minimize width.' or 'Minimize height.'")?;
        let (body, tolerances) = match body.split_once(". allow ") {
            Some((body, allow)) => (body, Some(Tolerances::sentence(allow)?)),
            None => (body, None),
        };
        let fields = brief::clauses(body, true)?;
        let get = |name: &str| {
            fields
                .get(name)
                .copied()
                .ok_or_else(|| format!("missing {name}"))
        };
        Request {
            tolerances,
            stroke_mm: get("stroke")?,
            speed_rpm: get("speed")?,
            resistance_n: get("force")?,
            guide_friction_n: fields.get("friction").copied().unwrap_or_default(),
            slider_kg: get("mass")?,
            drag_ns_m: fields.get("drag").copied().unwrap_or_default(),
            variation_pct: get("variation")?,
            max_torque_nm: get("torque")?,
            max_side_n: get("side force")?,
            max_guide_moment_nm: get("guide moment")?,
            max_width_mm: get("width")?,
            max_height_mm: get("height")?,
            objective: match goal {
                "width" => Objective::Width,
                "height" => Objective::Height,
                _ => return Err("minimize width or height".into()),
            },
        }
    };
    if !(0.0..=50.).contains(&q.variation_pct)
        || !(0.001..=10000.).contains(&q.max_guide_moment_nm)
        || ![q.max_width_mm, q.max_height_mm]
            .iter()
            .all(|v| v.is_finite() && *v > 0.)
    {
        return Err("expected 0..50% load variation, guide moment in 0.001..10000 Nm and positive finite dimensions".into());
    }
    for load in q.corners() {
        load.validate()?;
    }
    if let Some(t) = q.tolerances {
        t.validate()?;
    }
    Ok(q)
}
impl Request {
    fn nominal(self) -> Requirements {
        Requirements {
            stroke_mm: self.stroke_mm,
            offset_mm: 0.,
            speed_rpm: self.speed_rpm,
            slider_kg: self.slider_kg,
            resistance_n: self.resistance_n,
            guide_friction_n: self.guide_friction_n,
            drag_ns_m: self.drag_ns_m,
            max_torque_nm: self.max_torque_nm,
            max_side_n: self.max_side_n,
            max_rod_mm: 500,
        }
    }
    fn corners(self) -> [Requirements; 4] {
        let d = self.variation_pct / 100.;
        [
            (1. - d, 1. - d),
            (1. - d, 1. + d),
            (1. + d, 1. - d),
            (1. + d, 1. + d),
        ]
        .map(|(m, f)| Requirements {
            slider_kg: self.slider_kg * m,
            resistance_n: self.resistance_n * f,
            ..self.nominal()
        })
    }
    fn score(self, d: Drive) -> [f64; 2] {
        let [w, h] = envelope(d);
        match self.objective {
            Objective::Width => [w, h],
            Objective::Height => [h, w],
        }
    }
}

pub(super) fn envelope(d: Drive) -> [f64; 2] {
    let s = d.request.stroke_mm;
    if d.scotch_yoke {
        [s + 72., s + 66.]
    } else {
        [(1000. * d.rod_m).round() + s + 46., s + 20.]
    }
}
fn describe(d: Drive) -> Value {
    let [w, h] = envelope(d);
    json!({"family":if d.scotch_yoke {"scotch_yoke"} else {"slider_crank"},
        "rod_m":(!d.scotch_yoke).then_some(d.rod_m),"crank_m":d.crank_m,"stroke_m":d.stroke_m,
        "width_mm":w,"height_mm":h})
}

// At a fixed angle each signed reaction is affine in mass and resistance.
// The maximum absolute value on the rectangle occurs at a corner.
fn screen(q: Request, d: Drive, remaining: &mut usize) -> Result<(Outcome, Value), Value> {
    let mut entry = describe(d);
    let [w, h] = envelope(d);
    if w > q.max_width_mm || h > q.max_height_mm {
        entry["rejection"] = json!(if w > q.max_width_mm {
            "width"
        } else {
            "height"
        });
        return Ok((Outcome::Exceeded, entry));
    }
    let mut corners = Vec::new();
    let (mut torque, mut side) = (0_f64, 0_f64);
    let mut result = Outcome::WithinLimits;
    for mut load in q.corners() {
        // The pure couple on a centred yoke has magnitude |input torque|.
        if d.scotch_yoke {
            load.max_torque_nm = load.max_torque_nm.min(q.max_guide_moment_nm);
        }
        let mut loaded = d;
        loaded.request = load;
        let trial = loaded.test(remaining).map_err(|m| error("BUDGET", m))?;
        torque = torque.max(trial.torque_upper_nm);
        side = side.max(trial.side_upper_n);
        corners.push(
            json!({"slider_kg":load.slider_kg,"resistance_n":load.resistance_n,
            "peak_torque_nm":trial.peak_torque_nm,"peak_side_n":trial.peak_side_n,
            "peak_torque_at_rad":trial.peak_torque_at_rad,"peak_side_at_rad":trial.peak_side_at_rad,
            "torque_upper_nm":trial.torque_upper_nm,"side_upper_n":trial.side_upper_n,
            "samples":trial.samples,"outcome":trial.outcome}),
        );
        if trial.outcome == Outcome::Exceeded {
            result = Outcome::Exceeded;
            entry["rejection"] = json!(if trial.peak_torque_nm > q.max_torque_nm {
                "torque"
            } else if trial.peak_side_n > q.max_side_n {
                "side_force"
            } else {
                "guide_moment"
            });
            break;
        }
        if trial.outcome == Outcome::Unresolved {
            result = Outcome::Unresolved;
        }
    }
    if result == Outcome::Unresolved {
        entry["rejection"] = json!("unresolved_load_bound");
    }
    entry["corners"] = json!(corners);
    if result == Outcome::WithinLimits {
        entry["bounds"] = json!({"torque_nm":torque,"side_n":side,"guide_moment_nm":if d.scotch_yoke {torque} else {0.}});
    }
    Ok((result, entry))
}

pub(super) fn search(
    text: &str,
    out: &Path,
    budget: usize,
) -> Result<(Value, String, bool), Value> {
    let q = parse(text).map_err(|m| error("DESIGN_BRIEF", m))?;
    let nominal = q.nominal();
    let mut log = json!({"command":"design","requirements":q,"work_budget":budget,
        "max_geometry_attempts":MAX_BUILDS,"tie_break":"smaller other dimension",
        "assumptions":["centred load and slider","independent bounded mass and opposing resistance",
        "prescribed positive constant speed","ideal joints, massless links and block",
        "planar net guide force and centre moment","no gravity, impacts, wear or strength analysis"]});
    if q.guide_friction_n > 0. {
        log["assumptions"][3] =
            json!("fixed guide friction, ideal pivots, massless links and block");
    }
    let mut remaining = budget;
    let mut attempts = vec![];
    let mut verified = Vec::new();
    let mut unknown = Vec::new();
    let mut excluded = 0;
    let mut builds = 0;
    let mut nominal_fits = Vec::new();
    // Height is fixed and width increases with rod length. Stop a family
    // at its first accepted geometry, even when height is the primary goal.
    for yoke in [true, false] {
        let mut initial = None;
        for rod in 1..=if yoke { 1 } else { nominal.max_rod_mm } {
            let Some(d) = (if yoke {
                nominal.yoke()
            } else {
                nominal.size(rod)
            }) else {
                excluded += 1;
                continue;
            };
            let (outcome, mut entry) = screen(q, d, &mut remaining)?;
            if outcome != Outcome::WithinLimits {
                if outcome == Outcome::Unresolved {
                    unknown.push(q.score(d));
                }
                attempts.push(entry);
                continue;
            }
            let plan = if let Some(t) = q.tolerances {
                if initial.is_none() {
                    nominal_fits.push(d);
                    initial = Some(d);
                }
                let (outcome, plan) = t.plan(q, d, &mut entry, &mut remaining)?;
                if outcome != Outcome::WithinLimits {
                    if outcome == Outcome::Unresolved {
                        unknown.push(q.score(d));
                    }
                    attempts.push(entry);
                    continue;
                }
                plan
            } else {
                factory::Plan::default()
            };
            if builds == MAX_BUILDS {
                unknown.push(q.score(d));
                entry["rejection"] = json!("geometry_attempt_limit");
                attempts.push(entry);
                break;
            }
            builds += 1;
            match plan.verify(d, &mut remaining) {
                Ok((geometry, bundle)) => {
                    entry["verified"] = json!(true);
                    verified.push((d, entry, geometry, bundle));
                    break;
                }
                Err(m) if m.contains("budget") => return Err(error("BUDGET", m)),
                Err(m) => {
                    unknown.push(q.score(d));
                    entry["rejection"] = json!(m);
                    attempts.push(entry);
                }
            }
        }
    }
    log["rejected"] = json!(attempts);
    log["short_rods_excluded"] = json!(excluded);
    log["geometry_attempts"] = json!(builds);
    log["work_used"] = json!(budget - remaining);
    nominal_fits.sort_by(|a, b| q.score(*a).partial_cmp(&q.score(*b)).unwrap());
    if q.tolerances.is_some() {
        log["tolerance_scope"] = json!({"load_model":"continuous independent pitch, mass, resistance and angle ranges",
            "geometry":"nominal and pitch corners, tight slot and wide block, stationary stock fixed",
            "max_mesh_checks_per_candidate":5,"max_load_cells_per_candidate":65536,"max_cell_depth":24,
            "slot_grid_mm":[20.0,22.0,0.1],"baseline":"best nominal load and envelope screen, before manufacturing checks"});
        log["nominal_screen"] = json!(
            nominal_fits
                .iter()
                .copied()
                .map(describe)
                .collect::<Vec<_>>()
        );
    }
    verified.sort_by(|a, b| q.score(a.0).partial_cmp(&q.score(b.0)).unwrap());
    let Some((d, selected, geometry, _)) = verified.first() else {
        let status = if unknown.is_empty() {
            "no_grid_match"
        } else {
            "inconclusive"
        };
        log["status"] = json!(status);
        return Ok((log, format!("No verified mechanism ({status})."), false));
    };
    let best = unknown.iter().all(|s| *s >= q.score(*d));
    log["optimal_on_grid"] = json!(best);
    log["alternatives"] = json!(
        verified
            .iter()
            .skip(1)
            .map(|(_, entry, geometry, _)| json!({"design":entry,"geometry":geometry}))
            .collect::<Vec<_>>()
    );
    log["selected"] = selected.clone();
    log["geometry"] = geometry.clone();
    log["work"] = balance(*d, &mut remaining)?;
    log["work_used"] = json!(budget - remaining);
    log["status"] = json!("verified");
    let (d, _, _, mut bundle) = verified.remove(0);
    if let Some(first) = nominal_fits.first() {
        let changed = first.scotch_yoke != d.scotch_yoke
            || first.rod_m != d.rod_m
            || log["selected"]["slot_width_mm"]
                .as_f64()
                .is_some_and(|w| w > 20.);
        log["redesigned"] = json!(changed);
        if changed {
            if first.scotch_yoke != d.scotch_yoke {
                bundle.extras.push((
                    "baseline-motion.json".into(),
                    assembly::motion(*first).to_string(),
                ));
                bundle.extras.push((
                    "baseline-check.json".into(),
                    assembly::plan(*first).to_string(),
                ));
            }
            bundle
                .extras
                .push(("baseline.ax".into(), assembly::source(*first)));
        }
    }
    publish(out, text, d, bundle, &log)?;
    log["output"] = json!(out);
    let [w, h] = envelope(d);
    let family = if d.scotch_yoke {
        "Scotch yoke"
    } else {
        "slider-crank"
    };
    let detail = if q.tolerances.is_some() {
        let dimension = if d.scotch_yoke {
            format!("{} mm slot", log["selected"]["slot_width_mm"])
        } else {
            format!("{:.0} mm rod", 1000. * d.rod_m)
        };
        format!(
            " {dimension}. Redesigned after tolerance checks: {}.",
            log["redesigned"]
        )
    } else {
        String::new()
    };
    Ok((
        log,
        format!(
            "Verified {family}, {w} x {h} mm.{detail} Grid optimum established: {best}. Written to {}",
            out.display()
        ),
        true,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    const TEXT: &str = include_str!("../../../../examples/compact.txt");
    #[test]
    fn grammar_rejects_silent_constraints_and_out_of_domain_corners() {
        let q = parse(TEXT).unwrap();
        let encoded = json!(q);
        assert!(matches(&encoded.to_string()));
        assert_eq!(encoded, json!(parse(&encoded.to_string()).unwrap()));
        for (old, new) in [
            ("10%", "51%"),
            ("10%", "nan%"),
            ("2 kg", "95 kg"),
            ("180 rpm", "180 rpm and 1 mm offset"),
            ("390 mm", "390 mm, width to 450 mm"),
            ("Minimize width", "Minimize volume"),
            ("5.2 Nm", "5.2 N"),
        ] {
            assert!(parse(&TEXT.replace(old, new)).is_err(), "{new}");
        }
        assert!(
            brief::parse(
                &include_str!("../../../../examples/drive.txt")
                    .replace("180 rpm", "180 rpm, 5% load variation")
            )
            .is_err()
        );
    }
    #[test]
    fn moment_and_load_ranges_can_eliminate_a_nominal_match() {
        let mut q = parse(TEXT).unwrap();
        let d = q.nominal().yoke().unwrap();
        let mut budget = 1_000_000;
        let (outcome, row) = screen(q, d, &mut budget).unwrap();
        assert_eq!(outcome, Outcome::WithinLimits);
        assert_eq!(row["corners"].as_array().unwrap().len(), 4);
        assert_eq!(row["bounds"]["side_n"], 0.);
        assert_eq!(row["bounds"]["guide_moment_nm"], row["bounds"]["torque_nm"]);
        q.max_guide_moment_nm = 4.5;
        assert_eq!(
            screen(q, d, &mut budget).unwrap().1["rejection"],
            "guide_moment"
        );
        q.variation_pct = 0.;
        assert_eq!(screen(q, d, &mut budget).unwrap().0, Outcome::WithinLimits);
        assert!(screen(q, d, &mut 100).is_err());
    }
}
