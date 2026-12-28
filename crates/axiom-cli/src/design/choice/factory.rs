//! Tolerance stack for the two stock assemblies. See docs/algorithms/tolerance.md.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Tolerances {
    crank_mm: f64,
    rod_mm: f64,
    slot_width_mm: f64,
    block_width_mm: f64,
    stroke_error_mm: f64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "play_limit"
    )]
    max_slot_play_mm: Option<f64>,
}

fn play_limit<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    f64::deserialize(d).map(Some)
}

pub(super) fn required_object<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Tolerances>, D::Error> {
    Tolerances::deserialize(d).map(Some)
}

#[derive(Default)]
pub(super) struct Plan {
    widths: Option<[f64; 2]>,
    corners: Vec<Case>,
}

struct Case {
    actual: Drive,
    widths: Option<[f64; 2]>,
    size: [f64; 2],
}

impl Tolerances {
    pub(super) fn sentence(s: &str) -> Result<Self, String> {
        let mut values = BTreeMap::new();
        for item in s.split(',').map(str::trim) {
            let (name, v) = [
                "crank tolerance",
                "rod tolerance",
                "slot width tolerance",
                "block width tolerance",
                "stroke error",
                "maximum slot play",
            ]
            .into_iter()
            .find_map(|key| {
                item.strip_suffix(key)?
                    .trim()
                    .strip_suffix("mm")
                    .map(|v| (key, v))
            })
            .ok_or_else(|| format!("invalid tolerance '{item}'"))?;
            if values
                .insert(
                    name,
                    v.trim()
                        .parse::<f64>()
                        .map_err(|_| format!("invalid {name}"))?,
                )
                .is_some()
            {
                return Err(format!("duplicate {name}"));
            }
        }
        let get = |k: &str| values.get(k).copied().ok_or_else(|| format!("missing {k}"));
        Ok(Self {
            crank_mm: get("crank tolerance")?,
            rod_mm: get("rod tolerance")?,
            slot_width_mm: get("slot width tolerance")?,
            block_width_mm: get("block width tolerance")?,
            stroke_error_mm: get("stroke error")?,
            max_slot_play_mm: values.get("maximum slot play").copied(),
        })
    }
    pub(super) fn validate(self) -> Result<(), String> {
        if self
            .max_slot_play_mm
            .is_some_and(|v| !v.is_finite() || v < 0.)
        {
            return Err("expected nonnegative finite maximum slot play".into());
        }
        if ![
            self.crank_mm,
            self.rod_mm,
            self.slot_width_mm,
            self.block_width_mm,
        ]
        .into_iter()
        .all(|v| (0.0..=1.).contains(&v))
            || !self.stroke_error_mm.is_finite()
            || self.stroke_error_mm < 0.
        {
            return Err("expected symmetric manufacturing tolerances from 0 to 1 mm and a nonnegative stroke error limit".into());
        }
        Ok(())
    }

    pub(super) fn plan(
        self,
        q: Request,
        d: Drive,
        entry: &mut Value,
        remaining: &mut usize,
    ) -> Result<(Outcome, Plan), Value> {
        let dr = self.crank_mm;
        let dl = if d.scotch_yoke { 0. } else { self.rod_mm };
        let (s, l) = (q.stroke_mm, (1000. * d.rod_m).round());
        let [w, h] = envelope(d);
        let size = |delta: f64| {
            if d.scotch_yoke {
                [w, h]
            } else {
                [w + delta, h + 2. * delta]
            }
        };
        let [w_max, h_max] = size(dr);
        let mut plan = Plan::default();
        entry["nominal_bounds"] = entry["bounds"].take();
        entry["stroke_range_mm"] = json!([s - 2. * dr, s + 2. * dr]);
        entry["max_size_mm"] = json!([w_max, h_max]);
        let reject = |row: &mut Value, key: &str| {
            row["rejection"] = json!(key);
            Ok((Outcome::Exceeded, Plan::default()))
        };
        if 2. * dr > self.stroke_error_mm {
            return reject(entry, "stroke_error");
        }
        if w_max > q.max_width_mm {
            return reject(entry, "width_tolerance");
        }
        if h_max > q.max_height_mm {
            return reject(entry, "height_tolerance");
        }
        let gap = 1000. * assembly::GAP;
        let mut tight = None;
        if d.scotch_yoke {
            let stack = self.slot_width_mm + self.block_width_mm;
            // Increase only the slot opening, leaving the block and outside
            // envelope unchanged. Reserve a positive interval-check margin.
            let width = (200..=220)
                .map(|i| f64::from(i) / 10.)
                .find(|v| (*v - 18. - stack) * 0.5 > gap + 1e-9);
            let Some(width) = width else {
                return reject(entry, "slot_width_grid");
            };
            let min = (width - 18. - stack) * 0.5;
            entry["slot_width_mm"] = json!(width);
            entry["clearance_stack_mm"] = json!({"required":gap,"original_min_side":1.-0.5*stack,
                "side_range":[min,(width-18.+stack)*0.5],"slot_end_min":3.-dr,"guide_end_min":4.-dr});
            if let Some(limit) = self.max_slot_play_mm {
                let worst = width - 18. + stack;
                entry["slot_play_mm"] = json!({"min":2.*min,"max":worst,"limit":limit});
                // Every wider slot increases the free travel at reversal.
                if worst > limit + 1e-12 {
                    return reject(entry, "slot_play");
                }
            }
            plan.widths = Some([width, 18.]);
            tight = Some([width - self.slot_width_mm, 18. + self.block_width_mm]);
        } else {
            let hub = l - dl - s - 2. * dr;
            entry["clearance_stack_mm"] = json!({"required":gap,"guide_end_min":5.-dr-dl,
                "hub_span_min":hub,"required_hub_span":48.});
            if hub < 48. - 1e-10 {
                return reject(entry, "hub_span_tolerance");
            }
        }

        let mut loaded = d;
        if d.scotch_yoke {
            loaded.request.max_torque_nm = q.max_torque_nm.min(q.max_guide_moment_nm);
        }
        let test = loaded
            .test_tolerances(dr, dl, q.variation_pct, remaining)
            .map_err(|m| error("BUDGET", m))?;
        entry["tolerance_test"] = json!(test);
        if let Some(witness) = test.witness {
            let key = if witness.side_n > q.max_side_n {
                "side_force_tolerance"
            } else if witness.torque_nm > q.max_torque_nm {
                "torque_tolerance"
            } else {
                "guide_moment_tolerance"
            };
            return reject(entry, key);
        }
        if test.outcome != Outcome::WithinLimits {
            entry["rejection"] = json!("unresolved_tolerance_bound");
            return Ok((Outcome::Unresolved, plan));
        }
        entry["bounds"] = json!(test.bounds);
        // Check every nonduplicate pitch corner, combining the narrowest slot
        // and widest block. The continuous load test is independent of this set.
        for delta in [-dr, dr] {
            for shift in [-dl, dl] {
                if delta != 0. || shift != 0. || tight != plan.widths {
                    let actual = d
                        .with_pitches(s * 0.5 + delta, l + shift)
                        .ok_or_else(|| error("DESIGN_BRIEF", "pitch outside stock range"))?;
                    plan.corners.push(Case {
                        actual,
                        widths: tight,
                        size: size(delta),
                    });
                }
                if dl == 0. {
                    break;
                }
            }
            if dr == 0. {
                break;
            }
        }
        Ok((Outcome::WithinLimits, plan))
    }
}

impl Plan {
    pub(super) fn verify(
        &self,
        d: Drive,
        remaining: &mut usize,
    ) -> Result<(Value, Bundle), String> {
        let model = assembly::manufactured(d, d, self.widths);
        let mut geometry = assembly::verify(d, &model, remaining)?;
        let mut extras = Vec::new();
        let mut cases = Vec::new();
        for (i, case) in self.corners.iter().enumerate() {
            let actual = case.actual;
            let source = assembly::manufactured(actual, d, case.widths);
            let result = assembly::verify_size(actual, &source, case.size, remaining)
                .map_err(|e| format!("pitch corner {}: {e}", i + 1))?;
            let file = format!("limit-{}.ax", i + 1);
            cases.push(json!({"index":i+1,"crank_mm":actual.crank_m*1000.,
                "rod_mm":(!actual.scotch_yoke).then_some(actual.rod_m*1000.),
                "slot_block_widths_mm":case.widths,"geometry":result}));
            extras.push((file, source));
        }
        if !cases.is_empty() {
            geometry["tolerance_cases"] = json!(cases);
        }
        Ok((geometry, Bundle { model, extras }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axiom_language::Session;
    const TEXT: &str = include_str!("../../../../../examples/toleranced.txt");
    #[test]
    fn loose_slot_can_exclude_a_nonbinding_yoke() {
        let brief = include_str!("../../../../../examples/guided.txt");
        let q = parse(brief).unwrap();
        assert_eq!(q.nominal().guide_friction_n, 3.);
        assert_eq!(json!(parse(&json!(q).to_string()).unwrap()), json!(q));
        let mut t = q.tolerances.unwrap();
        let d = q.nominal().yoke().unwrap();
        let mut entry = describe(d);
        assert_eq!(
            t.plan(q, d, &mut entry, &mut 0).unwrap().0,
            Outcome::Exceeded
        );
        assert_eq!(entry["rejection"], "slot_play");
        t.max_slot_play_mm = Some(3.6);
        let mut accepted = describe(d);
        assert_eq!(
            t.plan(q, d, &mut accepted, &mut 2_000_000).unwrap().0,
            Outcome::WithinLimits
        );
        assert_eq!(accepted["slot_width_mm"], 20.3);
        assert!(parse(&brief.replace("3 mm maximum", "-1 mm maximum")).is_err());
        assert!(parse(&brief.replace("3 N guide", "-1 N guide")).is_err());
    }
    #[test]
    fn require_complete_tolerances() {
        let req = parse(TEXT).unwrap();
        assert_eq!(json!(parse(&json!(req).to_string()).unwrap()), json!(req));
        for changed in [
            TEXT.replace("0.25 mm", "1.01 mm"),
            TEXT.replace("0.25 mm", "-1 mm"),
            TEXT.replace("0.35 mm rod tolerance, ", ""),
            TEXT.replace("rod tolerance", "crank tolerance"),
            TEXT.replace("slot width tolerance", "slop"),
            TEXT.replace("stroke error", "stroke tolerance"),
        ] {
            assert!(parse(&changed).is_err());
        }
        let mut encoded = json!(req);
        encoded["tolerances"] = Value::Null;
        assert!(parse(&encoded.to_string()).is_err());
    }

    #[test]
    fn redesign_checks_fixed_stock_and_real_tight_slot() {
        let q = parse(TEXT).unwrap();
        let t = q.tolerances.unwrap();
        let d = q.nominal().yoke().unwrap();
        let mut entry = describe(d);
        let (result, plan) = t.plan(q, d, &mut entry, &mut 2_000_000).unwrap();
        assert_eq!(result, Outcome::WithinLimits);
        assert_eq!(entry["slot_width_mm"], 20.3);
        assert_eq!(plan.corners.len(), 2);
        let source = assembly::manufactured(d, d, plan.widths);
        let mut session = Session::new(&source).unwrap();
        let meshes = |s: &Session| {
            s.current()
                .parts
                .iter()
                .map(|part| (part.name.clone(), part.mesh.positions().to_vec()))
                .collect::<BTreeMap<_, _>>()
        };
        let original = meshes(&session);
        let edit = [
            ("crank", "40.25mm"),
            ("slotWidth", "19.65mm"),
            ("blockWidth", "18.65mm"),
        ];
        session.edit(&edit).unwrap();
        let tight = meshes(&session);
        assert_eq!(
            tight,
            meshes(&Session::with_settings(&source, &edit).unwrap())
        );
        for name in ["guide", "bed", "shaft"] {
            assert_eq!(original[name], tight[name]);
        }
        assert_ne!(original["block"], tight["block"]);
        let e = session.current();
        assert_eq!(e.scene.clearances.len(), 21);
        assert!(e.scene.rotation.max_error_rad < 1e-9 && e.scene.solve.max_hard_error_m < 1e-9);
        let rounded = e.scene.check_f32_clearance(&e.parts).unwrap();
        assert_eq!(rounded.len(), 21);
        let smallest = rounded
            .iter()
            .map(|c| c.query.solid_distance_m)
            .fold(f64::INFINITY, f64::min);
        assert!((smallest - 0.0005).abs() < 1e-8);
        let revision = session.revision();
        assert!(
            session
                .edit(&[("crank", "40mm"), ("slotWidth", "19.35mm")])
                .is_err()
        );
        assert_eq!(session.revision(), revision);
        assert_eq!(tight, meshes(&session));
        assert!(session.undo());
        assert_eq!(original, meshes(&session));
        assert!(session.redo());
        assert_eq!(tight, meshes(&session));
    }
    #[test]
    fn manufacturing_can_exclude_dimensions_before_geometry() {
        let mut q = parse(TEXT).unwrap();
        let d = q.nominal().size(163).unwrap();
        let mut entry = describe(d);
        let mut t = q.tolerances.unwrap();
        q.max_width_mm = 289.;
        assert_eq!(
            t.plan(q, d, &mut entry, &mut 0).unwrap().0,
            Outcome::Exceeded
        );
        assert_eq!(entry["rejection"], "width_tolerance");
        t.stroke_error_mm = 0.49;
        assert_eq!(
            t.plan(q, d, &mut entry, &mut 0).unwrap().0,
            Outcome::Exceeded
        );
        assert_eq!(entry["rejection"], "stroke_error");
    }
}
