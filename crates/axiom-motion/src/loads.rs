//! Ideal quasi-static transmission at specified poses. Signed demands are
//! delivered by the mechanism. Positive axial rod force denotes compression.
use super::*;
use serde::Serialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadPlan {
    pub start_s: f64,
    pub end_s: f64,
    pub steps: usize,
    loads: Vec<Demand>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Demand {
    joint: String,
    torque_nm: Option<f64>,
    force_n: Option<f64>,
}

#[derive(Serialize, Debug)]
pub struct LoadReport {
    pub work: usize,
    pub peak_abs_input_nm: f64,
    pub peak_abs_rod_n: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak_abs_slot_n: Option<f64>,
    pub max_power_residual_w: f64,
    pub samples: Vec<LoadSample>,
}
#[derive(Serialize, Debug)]
pub struct LoadSample {
    pub time_s: f64,
    pub input_torque_nm: BTreeMap<String, f64>,
    pub stages: Vec<Stage>,
    pub input_power_w: f64,
    pub delivered_power_w: f64,
}
#[derive(Serialize, Debug)]
pub struct Stage {
    pub input: String,
    pub output: String,
    pub kind: Kind,
    pub output_change_rad_or_m: f64,
    pub output_speed_rad_s_or_m_s: f64,
    pub demand_nm_or_n: f64,
    pub total_nm_or_n: f64,
    pub rod_compression_n: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot_force_n: Option<f64>,
    pub input_torque_nm: f64,
    pub output_per_input_rad: f64,
}

impl Joint {
    // Right-hand slope at an interior key. At the clip endpoint take the
    // incoming slope. A shorter driver is stationary after its final key.
    fn driver_speed(&self, t: f64, end: f64) -> f64 {
        let keys = &self.keys;
        let last = keys.len() - 1;
        if t >= keys[last][0] && (t < end || keys[last][0] < end) {
            return 0.;
        }
        let j = keys.partition_point(|k| k[0] <= t).min(last);
        let [a, x] = keys[j - 1];
        let [b, y] = keys[j];
        (y - x).to_radians() / (b - a)
    }
}

impl Timeline<'_> {
    pub fn transmit(&self, plan: &LoadPlan, budget: usize) -> Result<LoadReport> {
        if self.loops.is_empty()
            || plan.loads.is_empty()
            || plan.loads.len() > self.loops.len()
            || !(0. <= plan.start_s && plan.start_s < plan.end_s && plan.end_s <= self.duration)
            || !(1..=16384).contains(&plan.steps)
        {
            return Err(
                "expected output loads, an increasing interval inside the clip and 1..16384 steps"
                    .into(),
            );
        }
        let n = plan.steps + 1;
        let work = n * (self.joints.len() + 3 * self.loops.len());
        if work > budget || n * self.loops.len() > 65536 {
            return Err("transmission exceeds work budget or 65536 stage samples".into());
        }
        let mut external = vec![None; self.joints.len()];
        for d in &plan.loads {
            let i = self
                .loops
                .iter()
                .find(|l| self.joints[l.output].name == d.joint)
                .ok_or_else(|| format!("expected a linkage output, got '{}'", d.joint))?
                .output;
            let value = match (self.joints[i].kind, d.torque_nm, d.force_n) {
                (Kind::Slider, None, Some(f)) | (Kind::Hinge, Some(f), None) => f,
                _ => {
                    return Err(format!(
                        "use force_n for a slider or torque_nm for a hinge on '{}'",
                        d.joint
                    ));
                }
            };
            if !value.is_finite() || external[i].replace(value).is_some() {
                return Err(format!("expected one finite demand on '{}'", d.joint));
            }
        }
        let roots: std::collections::BTreeSet<_> = self
            .loops
            .iter()
            .map(|l| l.input)
            .filter(|&i| !self.loops.iter().any(|l| l.output == i))
            .collect();
        let mut report = LoadReport {
            work,
            peak_abs_input_nm: 0.,
            peak_abs_rod_n: 0.,
            peak_abs_slot_n: None,
            max_power_residual_w: 0.,
            samples: Vec::with_capacity(n),
        };
        for k in 0..n {
            let t = if k == plan.steps {
                plan.end_s
            } else {
                plan.start_s + (plan.end_s - plan.start_s) * (k as f64 / plan.steps as f64)
            };
            if report.samples.last().is_some_and(|s| s.time_s >= t) {
                return Err("load sample times collapse at f64 precision".into());
            }
            let q = self.joint_values(t)?;
            let mut speed = vec![0.; q.len()];
            for &i in &roots {
                speed[i] = self.joints[i].driver_speed(t, self.duration);
            }
            let mut factors = Vec::with_capacity(self.loops.len());
            let mut delivered = 0.;
            for l in &self.loops {
                let f = l.model.transmission(q[l.input].to_radians()).map_err(|e| {
                    format!(
                        "transmission '{}' at {t} s: {e:?}",
                        self.joints[l.output].name
                    )
                })?;
                speed[l.output] = speed[l.input] * f.ratio();
                delivered += external[l.output].unwrap_or_default() * speed[l.output];
                factors.push(f);
            }
            let mut net: Vec<_> = external
                .iter()
                .copied()
                .map(Option::unwrap_or_default)
                .collect();
            let mut stages = vec![];
            for (l, f) in self.loops.iter().zip(factors).rev() {
                let i = l.output;
                let joint = &self.joints[i];
                let [rod, torque] = f
                    .balance(net[i])
                    .map_err(|e| format!("load '{}' at {t} s: {e:?}", joint.name))?;
                net[l.input] += torque;
                let slot = matches!(l.model, linkage::Mechanism::Yoke(_));
                if slot {
                    report.peak_abs_slot_n =
                        Some(report.peak_abs_slot_n.unwrap_or_default().max(rod.abs()));
                } else {
                    report.peak_abs_rod_n = report.peak_abs_rod_n.max(rod.abs());
                }
                stages.push(Stage {
                    input: self.joints[l.input].name.clone(),
                    output: joint.name.clone(),
                    kind: joint.kind,
                    output_change_rad_or_m: if joint.kind == Kind::Slider {
                        q[i]
                    } else {
                        q[i].to_radians()
                    },
                    output_speed_rad_s_or_m_s: speed[i],
                    demand_nm_or_n: external[i].unwrap_or_default(),
                    total_nm_or_n: net[i],
                    rod_compression_n: if slot { 0. } else { rod },
                    slot_force_n: slot.then_some(rod),
                    input_torque_nm: torque,
                    output_per_input_rad: f.ratio(),
                });
            }
            stages.reverse();
            let mut input = 0.;
            let mut drivers = BTreeMap::new();
            for &i in &roots {
                input += net[i] * speed[i];
                report.peak_abs_input_nm = report.peak_abs_input_nm.max(net[i].abs());
                drivers.insert(self.joints[i].name.clone(), net[i]);
            }
            let residual = (input - delivered).abs();
            if !residual.is_finite() || !speed.iter().all(|x| x.is_finite()) {
                return Err("unrepresentable power or velocity".into());
            }
            report.max_power_residual_w = report.max_power_residual_w.max(residual);
            report.samples.push(LoadSample {
                time_s: t,
                input_torque_nm: drivers,
                stages,
                input_power_w: input,
                delivered_power_w: delivered,
            });
        }
        Ok(report)
    }
}
