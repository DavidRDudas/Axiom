//! Order-sensitive duty, plain bearings and a separate end-of-service run-up.
use super::*;
mod measurement;
pub use measurement::{Beam, Bedding, Stations};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunUp {
    pub critical_rpm: [f64; 2],
    pub damping: [f64; 2],
    pub eccentricity_mm: f64,
    pub end_rpm: f64,
    pub ramp_s: f64,
    pub hold_s: f64,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Peak {
    pub radius_mm: f64,
    pub time_s: f64,
    pub speed_rpm: f64,
    pub end_mm: f64,
    pub steps: u64,
}

impl RunUp {
    /// Rest initial conditions. Integrate each side of the acceleration jump separately.
    pub fn integrate(&self, per_turn: u32, budget: &mut u64) -> Result<Peak> {
        if !(32..=256).contains(&per_turn)
            || self.critical_rpm.iter().any(|&r| !valid(r, 1., 1e7))
            || self.damping.iter().any(|&z| !valid(z, 0.0001, 0.5))
            || !valid(self.end_rpm, 1., 100000.)
            || !valid(self.eccentricity_mm, 0., 1e5)
            || !valid(self.ramp_s, 0.001, 600.)
            || !valid(self.hold_s, 0., 60.)
        {
            return Err("invalid speed, ramp, damping, eccentricity or resolution".into());
        }
        let freq = self.critical_rpm.into_iter().fold(self.end_rpm, f64::max) / 60.;
        let counts = [self.ramp_s, self.hold_s].map(|t| (t * freq * per_turn as f64).ceil() as u64);
        let steps = counts[0] + counts[1];
        if steps > 2_000_000 || steps > *budget {
            return Err("run-up integration budget exceeded".into());
        }
        *budget -= steps;
        let [wx, wy] = self.critical_rpm.map(|r| r * PI / 30.);
        let dx = 2. * self.damping[0] * wx;
        let dy = 2. * self.damping[1] * wy;
        let speed = self.end_rpm * PI / 30.;
        let mut state = [0.; 4];
        let mut peak = Peak {
            radius_mm: 0.,
            time_s: 0.,
            speed_rpm: 0.,
            end_mm: 0.,
            steps,
        };
        for (duration, n, offset, omega, alpha, phase) in [
            (self.ramp_s, counts[0], 0., 0., speed / self.ramp_s, 0.),
            (
                self.hold_s,
                counts[1],
                self.ramp_s,
                speed,
                0.,
                speed * self.ramp_s / 2.,
            ),
        ] {
            if n == 0 {
                continue;
            }
            let h = duration / n as f64;
            let force = |t: f64| {
                let (s, c) = (phase + t * (omega + 0.5 * t * alpha)).sin_cos();
                let w2 = (omega + alpha * t).powi(2);
                [
                    self.eccentricity_mm * (w2 * c + alpha * s),
                    self.eccentricity_mm * (w2 * s - alpha * c),
                ]
            };
            let rhs = |[x, y, u, v]: [f64; 4], [fx, fy]: [f64; 2]| {
                [u, v, fx - dx * u - wx * wx * x, fy - dy * v - wy * wy * y]
            };
            let mut f = force(0.);
            for i in 1..=n {
                let t = h * i as f64;
                let mid = force(t - 0.5 * h);
                let shift = |k: [f64; 4], dt: f64| std::array::from_fn(|j| state[j] + dt * k[j]);
                let a = rhs(state, f);
                let b = rhs(shift(a, h / 2.), mid);
                let c = rhs(shift(b, h / 2.), mid);
                f = force(t);
                let d = rhs(shift(c, h), f);
                for j in 0..4 {
                    state[j] += h / 6. * (a[j] + 2. * (b[j] + c[j]) + d[j]);
                }
                let r2 = state[0] * state[0] + state[1] * state[1];
                if r2 > peak.radius_mm * peak.radius_mm {
                    peak.radius_mm = r2.sqrt();
                    peak.time_s = offset + t;
                    peak.speed_rpm = (omega + alpha * t) * 30. / PI;
                }
            }
        }
        peak.end_mm = state[0].hypot(state[1]);
        if !peak.end_mm.is_finite() {
            return Err("unstable run-up".into());
        }
        Ok(peak)
    }
}

// DCA in equivalent consumed life fractions. Failure is absorbing.
// The ratio form avoids dividing two extrapolated fatigue lives.
fn transfer(used: f64, previous: f64, next: f64, b: f64) -> f64 {
    if used == 0. || used >= 1. || previous == next {
        used
    } else {
        used.powf((next / previous).powf(0.4 / b))
    }
}

fn wear_volume(k: f64, load: f64, metres: f64) -> f64 {
    k * load * metres
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "test", rename_all = "snake_case", deny_unknown_fields)]
pub enum Experiment {
    ProbePassage {
        rig: RunUp,
        per_turn: u32,
        stations: Stations,
    },
    BearingHistory {
        bedding: Bedding,
        rate_mm3_nm: f64,
        area_mm2: f64,
        prior_m: f64,
        blocks: Vec<[f64; 2]>,
    },
    BeamMode {
        shaft: Beam,
    },
    Passage {
        rig: RunUp,
        per_turn: u32,
    },
    Wear {
        rate_mm3_nm: f64,
        load_n: f64,
        distance_m: f64,
        area_mm2: f64,
    },
    Sequence {
        coefficient_mpa: f64,
        exponent: f64,
        prior: Vec<[f64; 2]>,
        final_mpa: f64,
    },
}
impl Experiment {
    pub fn predict(&self) -> Result<Value> {
        match *self {
            Self::ProbePassage {
                rig,
                per_turn,
                stations,
            } => stations.observe(rig, per_turn),
            Self::BearingHistory {
                bedding,
                rate_mm3_nm,
                area_mm2,
                prior_m,
                ref blocks,
            } => bedding.history(rate_mm3_nm, area_mm2, prior_m, blocks),
            Self::BeamMode { shaft } => {
                let rpm = shaft.critical_rpm(128)?;
                let change = (shaft.critical_rpm(64)? - rpm).abs();
                Ok(json!({"critical_rpm":rpm,"modes":128,"change_from_64_rpm":change}))
            }
            Self::Passage { rig, per_turn } => Ok(json!(rig.integrate(per_turn, &mut 2_000_000)?)),
            Self::Wear {
                rate_mm3_nm: k,
                load_n: f,
                distance_m: s,
                area_mm2: a,
            } => {
                if !valid(k, 0., 1.)
                    || !valid(f, 0., 1e9)
                    || !valid(s, 0., 1e12)
                    || !valid(a, 1e-6, 1e8)
                {
                    return Err("invalid wear parameters".into());
                }
                let v = wear_volume(k, f, s);
                Ok(json!({"volume_mm3":v,"depth_mm":v/a}))
            }
            Self::Sequence {
                coefficient_mpa: a,
                exponent: b,
                ref prior,
                final_mpa: s,
            } => {
                let miner = super::Experiment::Life {
                    coefficient_mpa: a,
                    exponent: b,
                    prior: prior.clone(),
                    final_mpa: s,
                }
                .predict()?;
                let mut used = 0.;
                let mut prev = s;
                for &[stress, n] in prior {
                    if n == 0. {
                        continue;
                    }
                    used = transfer(used, prev, stress, b) + damage(stress, n, a, b);
                    prev = stress;
                    if used >= 1. {
                        break;
                    }
                }
                used = transfer(used, prev, s, b);
                let remaining = (1. - used).max(0.) / damage(s, 1., a, b);
                Ok(
                    json!({"miner":miner,"prior_damage":used,"remaining_cycles":remaining,"already_exhausted":used>=1.}),
                )
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Service {
    pub end_rpm: f64,
    pub ramp_s: f64,
    pub hold_s: f64,
    pub rate_mm3_nm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bedding: Option<Bedding>,
    pub wear_limit_mm: f64,
    pub load_pct: f64,
    pub coefficient_pct: f64,
    pub damping_pct: f64,
    pub ramp_pct: f64,
    pub wear_pct: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub rotor: Brief,
    pub service: Service,
}

#[derive(Clone, Debug, Serialize)]
pub struct Exposure {
    pub sequence: Option<f64>,
    pub reversed: Option<f64>,
    pub wear_mm: [f64; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bedding_mm: Option<[f64; 2]>,
    pub drift_mm: f64,
    pub worn_gap_mm: f64,
    pub passage_gap_mm: f64,
    pub passage_stress_mpa: f64,
    pub passage_linear: bool,
    pub peak: Peak,
    pub rig: RunUp,
}

#[derive(Clone, Debug, Serialize)]
pub struct Screen {
    pub nominal: Exposure,
    pub adverse: Exposure,
    pub scenarios: usize,
    pub steady_passed: bool,
}
#[derive(Clone, Debug, Serialize)]
struct Sweeps {
    nominal: (RunUp, Peak),
    worst: (RunUp, Peak),
    scenarios: usize,
}

fn dimensions(q: &Brief, d: Design, v: Variation) -> (f64, f64) {
    let d0 = d.diameter_mm - v.diameter_mm;
    let l1 = d.span_mm + v.span_mm;
    let e1 = q.overhang_mm + v.overhang_mm;
    let arm = if d.layout == Layout::Between {
        l1 / 4.
    } else {
        e1
    };
    let stress = q.material.stress_factor * 32. * arm / (PI * d0.powi(3));
    (d0, stress)
}
impl Request {
    fn validate(&self) -> Result<()> {
        self.rotor.validate()?;
        let s = self.service;
        if let Some(b) = s.bedding {
            b.validate()?;
        }
        if !valid(s.end_rpm, 1., 1e5)
            || !valid(s.ramp_s, 0.01, 300.)
            || !valid(s.hold_s, 0., 60.)
            || !valid(s.rate_mm3_nm, 0., 0.01)
            || !valid(s.wear_limit_mm, 0.00001, 1.)
            || !valid(s.load_pct, 0., 50.)
            || !valid(s.coefficient_pct, 0., 30.)
            || !valid(s.damping_pct, 0., 80.)
            || !valid(s.ramp_pct, 0., 80.)
            || !valid(s.wear_pct, 0., 500.)
        {
            return Err("invalid run-up, bearing or uncertainty settings".into());
        }
        Ok(())
    }
    fn sweeps(&self, t: &Trial, budget: &mut u64) -> Result<Sweeps> {
        let q = &self.rotor;
        let s = self.service;
        let base = RunUp {
            critical_rpm: [t.nominal.critical_rpm[0]; 2],
            damping: [q.damping; 2],
            eccentricity_mm: q.unbalance_gmm
                / (1000. * q.properties(t.design, Variation::default()).mmin),
            end_rpm: s.end_rpm,
            ramp_s: s.ramp_s,
            hold_s: s.hold_s,
        };
        let nominal = (base, base.integrate(48, budget)?);
        let mut worst = nominal;
        let v = q.variation;
        let [lo, hi] = t.envelope.critical_rpm;
        let mut scenarios = 1;
        for critical in [lo, t.nominal.critical_rpm[0], hi] {
            for scale in [1. - s.ramp_pct / 100., 1., 1. + s.ramp_pct / 100.] {
                let rig = RunUp {
                    damping: [q.damping * (1. - s.damping_pct / 100.); 2],
                    ramp_s: s.ramp_s * scale,
                    critical_rpm: [critical; 2],
                    eccentricity_mm: q.unbalance_gmm * (1. + v.unbalance_pct / 100.)
                        / (1000. * q.properties(t.design, v).mmin),
                    ..base
                };
                let peak = rig.integrate(48, budget)?;
                scenarios += 1;
                if peak.radius_mm > worst.1.radius_mm {
                    worst = (rig, peak)
                }
            }
        }
        Ok(Sweeps {
            nominal,
            worst,
            scenarios,
        })
    }
    fn exposure(
        &self,
        d: Design,
        a: &Assessment,
        (rig, peak): (RunUp, Peak),
        adverse: bool,
    ) -> Exposure {
        let q = &self.rotor;
        let s = self.service;
        let scale = if adverse { 0.01 } else { 0. };
        let v = if adverse {
            q.variation
        } else {
            Variation::default()
        };
        let p = q.properties(d, v);
        let (dia, stress) = dimensions(q, d, v);
        let l0 = d.span_mm - v.span_mm;
        let e0 = q.overhang_mm - v.overhang_mm;
        let e1 = q.overhang_mm + v.overhang_mm;
        let k = s.rate_mm3_nm * (1. + scale * s.wear_pct);
        let load = scale * s.load_pct;
        let m = q.material;
        let coeff = m.coefficient_mpa * (1. - scale * s.coefficient_pct);
        let sequence = |reverse: bool| -> Option<f64> {
            let mut prev: Option<usize> = None;
            let mut used = 0.;
            for j in 0..q.duty.len() {
                let i = if reverse { q.duty.len() - 1 - j } else { j };
                let b = q.duty[i];
                let high = a.blocks[i].equivalent_mpa?;
                if let Some(last) = prev {
                    // Geometry is shared between blocks and cancels in their
                    // stress ratio. Bound the transfer and increment separately.
                    let ratio = if adverse {
                        let f = b.radial_n * (1. - load);
                        let g = q.duty[last].radial_n * (1. + load);
                        let weight = 9.80665 * if f < g { p.mmin } else { p.mmax };
                        (f + weight) / (g + weight)
                            * (1. - a.blocks[last].mean_mpa / m.ultimate_mpa)
                    } else {
                        high / a.blocks[last].equivalent_mpa?
                    };
                    used = transfer(used, 1., ratio, m.exponent);
                }
                used += damage(high, b.cycles as f64, coeff, m.exponent);
                if !used.is_finite() {
                    return None;
                }
                if used >= 1. {
                    break;
                }
                prev = Some(i);
            }
            Some(used)
        };
        // Absolute reaction multipliers at the pins. Static load plus elastic
        // orbit force is a screening proxy for normal load on each sleeve.
        let arms = match d.layout {
            Layout::Between => [0.5, 0.5],
            Layout::Overhung => [e1 / l0, 1. + e1 / l0],
        };
        let mut wear = [0.; 2];
        let mut bedding_mm = s.bedding.map(|_| [0.; 2]);
        let mut prior_m = 0.;
        for (block, duty) in a.blocks.iter().zip(&q.duty) {
            let force = duty.radial_n * (1. + load) + p.mmax * 9.80665 + block.mean_mpa / stress;
            let metres = PI * (d.diameter_mm + v.diameter_mm) * 0.001 * duty.cycles as f64;
            // Use the shortest prior travel and longest current travel
            // to bound the decaying excess rate independently across blocks.
            let extra = s.bedding.map_or(0., |b| b.extra(prior_m, metres));
            for i in 0..2 {
                wear[i] += wear_volume(k, force * arms[i], metres) / (dia * 14.);
                if let Some(add) = &mut bedding_mm {
                    let depth = wear_volume(k, force * arms[i], extra) / (dia * 14.);
                    wear[i] += depth;
                    add[i] += depth;
                }
            }
            prior_m += PI * dia * 0.001 * duty.cycles as f64;
        }
        // Allow independent wear directions, including disk edge motion due to tilt.
        let drift_mm = arms[0] * wear[0] + arms[1] * wear[1] + 9. * (wear[0] + wear[1]) / l0;
        let gravity = p.mmax * 9.80665;
        let tilt = if d.layout == Layout::Overhung {
            1.5 / e0
        } else {
            0.
        };
        let reach = (peak.radius_mm + gravity * p.cmax) * (1. + 9. * tilt);
        Exposure {
            sequence: sequence(false),
            reversed: sequence(true),
            wear_mm: wear,
            bedding_mm,
            drift_mm,
            worn_gap_mm: a.remaining_gap_mm - drift_mm,
            passage_gap_mm: d.gap_mm - v.gap_mm - drift_mm - reach,
            passage_stress_mpa: (gravity + peak.radius_mm / p.cmin) * stress,
            passage_linear: (peak.radius_mm + gravity * p.cmax) <= 0.05 * l0
                && (peak.radius_mm + gravity * p.cmax) * tilt <= 0.05,
            peak,
            rig,
        }
    }
    pub fn search(&self) -> Result<Report> {
        self.validate()?;
        let q = &self.rotor;
        let s = self.service;
        let mut high = q.clone();
        high.damping *= 1. - s.damping_pct / 100.;
        high.material.coefficient_mpa *= 1. - s.coefficient_pct / 100.;
        for b in &mut high.duty {
            b.radial_n *= 1. + s.load_pct / 100.
        }
        let mut budget = 30_000_000;
        let mut cache = BTreeMap::new();
        q.traverse(|[layout, dia, span, _], t| {
            let key = (layout, dia, span);
            let sweeps = match cache.entry(key) {
                std::collections::btree_map::Entry::Occupied(o) => o.into_mut(),
                std::collections::btree_map::Entry::Vacant(v) => {
                    v.insert(self.sweeps(t, &mut budget)?)
                }
            };
            let steady_passed = t.envelope.failures.is_empty();
            t.envelope = high.evaluate(t.design, q.variation);
            let nominal = self.exposure(t.design, &t.nominal, sweeps.nominal, false);
            let adverse = self.exposure(t.design, &t.envelope, sweeps.worst, true);
            for (x, a) in [(&nominal, &mut t.nominal), (&adverse, &mut t.envelope)] {
                for (flag, reason) in [
                    (
                        x.sequence.is_none_or(|val| val >= 1. || val > q.max_damage),
                        "SEQUENCE",
                    ),
                    (
                        x.wear_mm.iter().any(|&depth| depth > s.wear_limit_mm),
                        "BEARING_WEAR",
                    ),
                    (x.worn_gap_mm < q.min_gap_mm, "WORN_GAP"),
                    (x.passage_gap_mm < q.min_gap_mm, "RUNUP_GAP"),
                    (!x.passage_linear, "RUNUP_DEFLECTION"),
                    (x.passage_stress_mpa >= q.material.yield_mpa, "RUNUP_YIELD"),
                ] {
                    if flag {
                        a.failures.push(reason)
                    }
                }
            }
            t.lifecycle = Some(Screen {
                nominal,
                adverse,
                scenarios: sweeps.scenarios,
                steady_passed,
            });
            Ok(())
        })
    }
}
