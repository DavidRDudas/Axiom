//! Steady synchronous single-disk rotors. The search does not construct meshes.
pub mod lifecycle;
use super::Result;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, f64::consts::PI};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    Between,
    Overhung,
}
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    pub layout: Layout,
    pub diameter_mm: f64,
    pub span_mm: f64,
    pub gap_mm: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub layouts: Vec<Layout>,
    pub diameters_mm: Vec<f64>,
    pub spans_mm: Vec<f64>,
    pub gaps_mm: Vec<f64>,
}
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variation {
    pub diameter_mm: f64,
    pub span_mm: f64,
    pub overhang_mm: f64,
    pub gap_mm: f64,
    pub mass_pct: f64,
    pub unbalance_pct: f64,
    pub support_pct: f64,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub modulus_mpa: f64,
    pub yield_mpa: f64,
    pub ultimate_mpa: f64,
    pub coefficient_mpa: f64,
    pub exponent: f64,
    pub stress_factor: f64,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Duty {
    pub rpm: f64,
    pub radial_n: f64,
    pub cycles: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Brief {
    pub start: Design,
    pub catalog: Catalog,
    pub variation: Variation,
    pub material: Material,
    pub support_n_mm: Option<f64>,
    pub shaft_fraction: f64,
    pub overhang_mm: f64,
    pub damping: f64,
    pub unbalance_gmm: f64,
    pub min_gap_mm: f64,
    pub max_damage: f64,
    pub gap_cost_g_per_mm: f64,
    pub duty: Vec<Duty>,
    pub budget: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Block {
    pub speed_ceiling_rpm: f64,
    pub peak_ratio: f64,
    pub static_mm: f64,
    pub orbit_mm: f64,
    pub gap_mm: f64,
    pub alternating_mpa: f64,
    pub mean_mpa: f64,
    pub equivalent_mpa: Option<f64>,
    pub damage: Option<f64>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Assessment {
    pub critical_rpm: [f64; 2],
    pub remaining_gap_mm: f64,
    pub damage: Option<f64>,
    pub peak_stress_mpa: f64,
    pub worst_gap_block: usize,
    pub blocks: Vec<Block>,
    pub failures: Vec<&'static str>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Trial {
    pub design: Design,
    pub rotating_g: f64,
    pub score_g: f64,
    pub nominal: Assessment,
    pub envelope: Assessment,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lifecycle: Option<lifecycle::Screen>,
    pub edit: &'static str,
    pub step: usize,
    pub parent: Option<usize>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub evaluated: usize,
    pub possible: usize,
    pub complete: bool,
    pub feasible: usize,
    pub nominal_only: usize,
    pub rejected: BTreeMap<&'static str, usize>,
    pub trace: Vec<Trial>,
    pub selected: Option<Trial>,
    pub pareto: Vec<Design>,
}
fn valid(v: f64, a: f64, b: f64) -> bool {
    (a..=b).contains(&v)
}
// Disk translation under one newton, with the bearing planes treated as pins.
pub fn compliance(layout: Layout, d: f64, l: f64, e: f64, modulus: f64) -> f64 {
    let ei = modulus * PI * d.powi(4) / 64.;
    match layout {
        Layout::Between => l.powi(3) / (48. * ei),
        Layout::Overhung => e * e * (l + e) / (3. * ei),
    }
}
fn denominator(r: f64, z: f64) -> f64 {
    (1. - r * r).hypot(2. * z * r)
}
pub fn amplification(r: f64, z: f64) -> f64 {
    r * r / denominator(r, z)
}
fn support_compliance(stiffness: Option<f64>) -> f64 {
    stiffness.map_or(0., |k| 1. / k)
}
fn critical(c: f64, mass: f64) -> f64 {
    30. / PI * (1000. / (c * mass)).sqrt()
}
fn modal_mass(disk: f64, shaft: f64, fraction: f64) -> f64 {
    disk + shaft * fraction
}
fn disk_kg(d: f64) -> f64 {
    PI * 0.25 * (10000. - d * d) * 18. * 7.85e-6
}
fn damage(stress: f64, n: f64, a: f64, b: f64) -> f64 {
    n * (stress / a).powf(1. / b)
}
struct Properties {
    cmax: f64,
    cmin: f64,
    mmin: f64,
    mmax: f64,
}
type Key = [usize; 4];
impl Brief {
    fn validate(&self) -> Result<(Key, Key)> {
        let q = self;
        let c = &q.catalog;
        let v = q.variation;
        let m = q.material;
        if !valid(v.support_pct, 0., 50.)
            || !valid(q.shaft_fraction, 0., 1.)
            || q.support_n_mm.is_some_and(|k| !valid(k, 1., 1e8))
            || q.support_n_mm.is_none() && v.support_pct != 0.
        {
            return Err(
                "use positive support stiffness and a shaft modal fraction in [0,1]".into(),
            );
        }
        let start = q.start;
        let mut first = [0; 4];
        let mut sizes = [0; 4];
        if c.layouts.len() > 2 || c.layouts.windows(2).any(|v| v[0] == v[1]) {
            return Err("use one or both distinct rotor layouts".into());
        }
        sizes[0] = c.layouts.len();
        first[0] = c
            .layouts
            .iter()
            .position(|&x| x == start.layout)
            .ok_or("initial layout outside catalog")?;
        for (j, (values, initial, low, high)) in [
            (&c.diameters_mm, start.diameter_mm, 6., 25.),
            (&c.spans_mm, start.span_mm, 90., 500.),
            (&c.gaps_mm, start.gap_mm, 0.1, 8.),
        ]
        .into_iter()
        .enumerate()
        {
            if values.len() > 96
                || values.iter().any(|&x| !valid(x, low, high))
                || values.windows(2).any(|w| w[1] - w[0] < 0.001)
            {
                return Err("catalog values must be increasing within dimensional limits".into());
            }
            first[j + 1] = values
                .iter()
                .position(|&x| x == initial)
                .ok_or("initial dimensions outside catalog")?;
            sizes[j + 1] = values.len();
        }
        if sizes.iter().product::<usize>() > 4096 || !(1..=4096).contains(&q.budget) {
            return Err("limit grid and evaluation budget to 4096 each".into());
        }
        for (x, a, b) in [
            (v.diameter_mm, 0., 1.),
            (v.span_mm, 0., 5.),
            (v.overhang_mm, 0., 5.),
            (v.gap_mm, 0., 2.),
            (v.mass_pct, 0., 20.),
            (v.unbalance_pct, 0., 100.),
            (q.overhang_mm, 35., 160.),
            (q.unbalance_gmm, 0., 2000.),
            (q.damping, 0.001, 0.4),
            (q.min_gap_mm, 0.01, 5.),
            (q.max_damage, 0.001, 1.),
            (q.gap_cost_g_per_mm, 0., 10000.),
            (m.modulus_mpa, 10000., 500000.),
            (m.yield_mpa, 10., 4000.),
            (m.ultimate_mpa, m.yield_mpa, 5000.),
            (m.stress_factor, 1., 6.),
            (m.coefficient_mpa, 50., 10000.),
            (m.exponent, 0.03, 0.5),
        ] {
            if !valid(x, a, b) {
                return Err("invalid tolerances, limits, rotor or fatigue inputs".into());
            }
        }
        if !(1..=12).contains(&q.duty.len())
            || q.duty.iter().any(|b| {
                !valid(b.rpm, 1., 100000.)
                    || !valid(b.radial_n, 0., 10000.)
                    || !(1..=1_000_000_000_000).contains(&b.cycles)
            })
        {
            return Err(
                "use 1..12 positive duty blocks with rpm, nonnegative radial load and whole cycles"
                    .into(),
            );
        }
        Ok((first, sizes))
    }
    fn properties(&self, d: Design, v: Variation) -> Properties {
        let m = self.material;
        let [d0, d1] = [d.diameter_mm - v.diameter_mm, d.diameter_mm + v.diameter_mm];
        let [l0, l1] = [d.span_mm - v.span_mm, d.span_mm + v.span_mm];
        let [e0, e1] = [
            self.overhang_mm - v.overhang_mm,
            self.overhang_mm + v.overhang_mm,
        ];
        let mount = |scale| support_compliance(self.support_n_mm.map(|k| k * scale));
        let cmax =
            compliance(d.layout, d0, l1, e1, m.modulus_mpa) + mount(1. - v.support_pct / 100.);
        let cmin =
            compliance(d.layout, d1, l0, e0, m.modulus_mpa) + mount(1. + v.support_pct / 100.);
        let shaft = |dia: f64, l: f64, e: f64| {
            PI * dia.powi(2)
                * 0.25
                * 7.85e-6
                * (l + 24. + if d.layout == Layout::Overhung { e } else { 0. })
        };
        // Bound the two mass contributions separately so an interior diameter
        // cannot escape the interval. Treat support flexure as pure translation.
        let mmin = modal_mass(disk_kg(d1), shaft(d0, l0, e0), self.shaft_fraction)
            * (1. - v.mass_pct / 100.);
        let mmax = modal_mass(disk_kg(d0), shaft(d1, l1, e1), self.shaft_fraction)
            * (1. + v.mass_pct / 100.);
        Properties {
            cmax,
            cmin,
            mmin,
            mmax,
        }
    }
    fn evaluate(&self, d: Design, v: Variation) -> Assessment {
        let m = self.material;
        let d0 = d.diameter_mm - v.diameter_mm;
        let l0 = d.span_mm - v.span_mm;
        let l1 = d.span_mm + v.span_mm;
        let e0 = self.overhang_mm - v.overhang_mm;
        let e1 = self.overhang_mm + v.overhang_mm;
        let Properties {
            cmax,
            cmin,
            mmin,
            mmax,
        } = self.properties(d, v);
        let critical_rpm = [critical(cmax, mmax), critical(cmin, mmin)];
        let z = self.damping;
        let u = self.unbalance_gmm * (1. + v.unbalance_pct / 100.);
        let (arm, tilt) = match d.layout {
            Layout::Between => (l1 / 4., 0.),
            Layout::Overhung => (e1, 1.5 / e0),
        };
        let stress = m.stress_factor * 32. * arm / (PI * d0.powi(3));
        let mut peak_stress_mpa: f64 = 0.;
        let mut remaining_gap_mm = f64::INFINITY;
        let mut worst_gap_block = 0;
        let mut total = Some(0.);
        let mut linear = true;
        let mut blocks = vec![];
        for (i, b) in self.duty.iter().enumerate() {
            let w = b.rpm * PI / 30.;
            let rmax = b.rpm / critical_rpm[0];
            let dip = (1. - 2. * z * z).sqrt();
            // The peak of r²/Q occurs at 1/dip. The peak of 1/Q occurs at dip.
            let peak_ratio = rmax.min(1. / dip);
            let orbit_mm = u / (1000. * mmin) * amplification(peak_ratio, z);
            let elastic_n = (orbit_mm / cmin).min(u * 1e-6 * w * w / denominator(rmax.min(dip), z));
            let load = b.radial_n + mmax * 9.80665;
            let static_mm = cmax * load;
            let displacement = static_mm + orbit_mm;
            let gap_mm = d.gap_mm - v.gap_mm - displacement * (1. + 9. * tilt);
            linear &= displacement <= l0 * 0.05 && tilt * displacement <= 0.05;
            if gap_mm < remaining_gap_mm {
                remaining_gap_mm = gap_mm;
                worst_gap_block = i;
            }
            // In a co-rotating section, gravity and stationary loads alternate. The
            // synchronous bending vector is stationary in the material frame.
            let alternating_mpa = stress * load;
            let mean_mpa = stress * elastic_n;
            peak_stress_mpa = peak_stress_mpa.max(alternating_mpa + mean_mpa);
            let equivalent_mpa = if mean_mpa < m.ultimate_mpa {
                Some(alternating_mpa / (1. - mean_mpa / m.ultimate_mpa))
            } else {
                None
            };
            let part = equivalent_mpa
                .map(|s| damage(s, b.cycles as f64, m.coefficient_mpa, m.exponent))
                .filter(|x| x.is_finite());
            total = total
                .zip(part)
                .map(|(a, b)| a + b)
                .filter(|x| x.is_finite());
            blocks.push(Block {
                speed_ceiling_rpm: b.rpm,
                peak_ratio,
                static_mm,
                orbit_mm,
                gap_mm,
                alternating_mpa,
                mean_mpa,
                equivalent_mpa,
                damage: part,
            });
        }
        let mut failures = vec![];
        if remaining_gap_mm < self.min_gap_mm {
            failures.push("DYNAMIC_GAP");
        }
        if peak_stress_mpa >= m.yield_mpa {
            failures.push("YIELD");
        }
        if !linear {
            failures.push("DEFLECTION");
        }
        if total.is_none() {
            failures.push("FATIGUE_DOMAIN");
        }
        if total.is_some_and(|x| x > self.max_damage) {
            failures.push("FATIGUE");
        }
        Assessment {
            critical_rpm,
            remaining_gap_mm,
            damage: total,
            peak_stress_mpa,
            worst_gap_block,
            blocks,
            failures,
        }
    }
    fn trial(&self, k: Key, step: usize, parent: Option<usize>, edit: &'static str) -> Trial {
        let c = &self.catalog;
        let design = Design {
            layout: c.layouts[k[0]],
            diameter_mm: c.diameters_mm[k[1]],
            span_mm: c.spans_mm[k[2]],
            gap_mm: c.gaps_mm[k[3]],
        };
        let length = design.span_mm
            + if design.layout == Layout::Between {
                24.
            } else {
                self.overhang_mm + 24.
            };
        let rotating_g = 1000. * disk_kg(design.diameter_mm)
            + length * PI * design.diameter_mm.powi(2) * 0.25 * 0.00785;
        let score_g = rotating_g + self.gap_cost_g_per_mm * design.gap_mm;
        Trial {
            design,
            rotating_g,
            score_g,
            nominal: self.evaluate(design, Variation::default()),
            envelope: self.evaluate(design, self.variation),
            lifecycle: None,
            edit,
            step,
            parent,
        }
    }
    pub fn search(&self) -> Result<Report> {
        self.traverse(|_, _| Ok(()))
    }
    fn traverse(&self, mut screen: impl FnMut(Key, &mut Trial) -> Result<()>) -> Result<Report> {
        let (start, sizes) = self.validate()?;
        let possible = sizes.iter().product();
        let mut seen = std::collections::BTreeSet::from([start]);
        let mut queue = std::collections::VecDeque::from([(start, None, "start")]);
        let mut trials = Vec::new();
        let mut rejected = BTreeMap::new();
        let mut nominal_only = 0;
        let labels = [
            "change layout",
            "change layout",
            "thin shaft",
            "thicken shaft",
            "shorten span",
            "lengthen span",
            "narrow gap",
            "widen gap",
        ];
        // One axis per edge. Explore equal edit counts together. The diagnosis
        // controls which neighbor is offered first at the next depth.
        while let Some((key, parent, edit)) = queue.pop_front() {
            let id = trials.len();
            let mut trial = self.trial(key, id, parent, edit);
            screen(key, &mut trial)?;
            let faults = &trial.envelope.failures;
            for f in faults {
                *rejected.entry(*f).or_default() += 1;
            }
            if !faults.is_empty() && trial.nominal.failures.is_empty() {
                nominal_only += 1;
            }
            let order = if faults.iter().any(|s| *s != "DYNAMIC_GAP") {
                [3, 4, 0, 1, 7, 2, 5, 6]
            } else if !faults.is_empty() {
                [7, 3, 4, 0, 1, 6, 2, 5]
            } else {
                [2, 6, 4, 0, 1, 3, 5, 7]
            };
            for j in order {
                let axis = j / 2;
                let mut k = key;
                match j % 2 {
                    0 if k[axis] > 0 => k[axis] -= 1,
                    1 if k[axis] + 1 < sizes[axis] => k[axis] += 1,
                    _ => continue,
                }
                if seen.insert(k) {
                    queue.push_back((k, Some(id), labels[j]));
                }
            }
            trials.push(trial);
            if trials.len() == self.budget {
                break;
            }
        }
        let mut ok = trials
            .iter()
            .filter(|a| a.envelope.failures.is_empty())
            .collect::<Vec<_>>();
        let feasible = ok.len();
        ok.sort_by(|a, b| {
            a.rotating_g
                .total_cmp(&b.rotating_g)
                .then(a.design.gap_mm.total_cmp(&b.design.gap_mm))
                .then(a.step.cmp(&b.step))
        });
        let mut limit = f64::INFINITY;
        let mut pareto = vec![];
        for a in &ok {
            if a.design.gap_mm < limit {
                pareto.push(a.design);
                limit = a.design.gap_mm;
            }
        }
        let selected = ok
            .into_iter()
            .min_by(|a, b| {
                a.score_g
                    .total_cmp(&b.score_g)
                    .then(a.rotating_g.total_cmp(&b.rotating_g))
                    .then(a.step.cmp(&b.step))
            })
            .cloned();
        let closest = selected.as_ref().unwrap_or_else(|| {
            trials
                .iter()
                .min_by(|a, b| {
                    let penalty = |x: &Assessment| {
                        (1. - x.remaining_gap_mm / self.min_gap_mm).max(0.)
                            + (x.peak_stress_mpa / self.material.yield_mpa - 1.).max(0.)
                            + (x.damage.unwrap_or(f64::INFINITY) / self.max_damage - 1.).max(0.)
                    };
                    a.envelope
                        .failures
                        .len()
                        .cmp(&b.envelope.failures.len())
                        .then(penalty(&a.envelope).total_cmp(&penalty(&b.envelope)))
                })
                .unwrap()
        });
        let mut trace = vec![closest.clone()];
        while let Some(i) = trace.last().unwrap().parent {
            trace.push(trials[i].clone());
        }
        trace.reverse();
        Ok(Report {
            possible,
            evaluated: trials.len(),
            complete: trials.len() == possible,
            feasible,
            nominal_only,
            rejected,
            trace,
            selected,
            pareto,
        })
    }
}

// Independent material and rig checks share the same damage and transfer functions.
#[derive(Serialize, Deserialize)]
#[serde(tag = "test", rename_all = "snake_case", deny_unknown_fields)]
pub enum Experiment {
    Critical {
        shaft_n_mm: f64,
        support_n_mm: f64,
        disk_kg: f64,
        shaft_kg: f64,
        shaft_fraction: f64,
    },
    Life {
        coefficient_mpa: f64,
        exponent: f64,
        prior: Vec<[f64; 2]>,
        final_mpa: f64,
    },
    Sweep {
        critical_rpm: f64,
        damping: f64,
        reference: Vec<[f64; 2]>,
        rpm: Vec<f64>,
    },
    Balance {
        baseline: [f64; 2],
        opposed: [[f64; 2]; 2],
        angles_deg: Vec<f64>,
    },
}
impl Experiment {
    pub fn predict(&self) -> Result<serde_json::Value> {
        use serde_json::json;
        match self {
            Self::Critical {
                shaft_n_mm: k,
                support_n_mm: s,
                disk_kg: d,
                shaft_kg: m,
                shaft_fraction: f,
            } => {
                if !valid(*k, 1., 1e8)
                    || !valid(*s, 1., 1e8)
                    || !valid(*d, 0.001, 1e5)
                    || !valid(*m, 0., 1e5)
                    || !valid(*f, 0., 1.)
                {
                    return Err("invalid rig parameters".into());
                }
                let mass = modal_mass(*d, *m, *f);
                let c = 1. / k;
                Ok(
                    json!({"rigid_disk_rpm":critical(c,*d),"rigid_modal_rpm":critical(c,mass),
                  "supported_rpm":critical(c+support_compliance(Some(*s)),mass)}),
                )
            }
            Self::Life {
                coefficient_mpa: a,
                exponent: b,
                prior,
                final_mpa: s,
            } => {
                if !valid(*a, 50., 10000.)
                    || !valid(*b, 0.03, 0.5)
                    || !valid(*s, 1., 5000.)
                    || prior.len() > 12
                    || prior
                        .iter()
                        .any(|p| !valid(p[0], 1., 5000.) || !valid(p[1], 0., 1e12))
                {
                    return Err("invalid material or fatigue blocks".into());
                }
                let used = prior
                    .iter()
                    .map(|p| damage(p[0], p[1], *a, *b))
                    .sum::<f64>();
                Ok(
                    json!({"prior_damage":used,"remaining_cycles":(1.-used).max(0.)/damage(*s,1.,*a,*b),"already_exhausted":used>=1.}),
                )
            }
            Self::Sweep {
                critical_rpm: c,
                damping: z,
                reference,
                rpm,
            } => {
                if !valid(*c, 10., 1e6)
                    || !valid(*z, 0.001, 0.4)
                    || !(2..=32).contains(&reference.len())
                    || reference
                        .iter()
                        .any(|p| !valid(p[0], 1., 1e5) || !valid(p[1], 0., 1e6))
                    || reference.windows(2).any(|w| w[1][0] - w[0][0] < 0.1)
                    || !(1..=128).contains(&rpm.len())
                    || rpm
                        .iter()
                        .any(|x| !valid(*x, 1., 1e5) || reference.iter().any(|p| p[0] == *x))
                {
                    return Err(
                        "use sorted calibration readings and independent target speeds".into(),
                    );
                }
                // Constant effective bow and imbalance, assumed collinear in this amplitude-only fit.
                let rows = reference
                    .iter()
                    .map(|&[w, y]| [(w / c).powi(2), y * denominator(w / c, *z)])
                    .collect::<Vec<_>>();
                let n = rows.len() as f64;
                let x = rows.iter().map(|p| p[0]).sum::<f64>() / n;
                let y = rows.iter().map(|p| p[1]).sum::<f64>() / n;
                let beta = rows.iter().map(|p| (p[0] - x) * (p[1] - y)).sum::<f64>()
                    / rows.iter().map(|p| (p[0] - x).powi(2)).sum::<f64>();
                let alpha = y - beta * x;
                let outputs = rpm
                    .iter()
                    .map(|w| {
                        let r = w / c;
                        (alpha / denominator(r, *z) + beta * amplification(r, *z)).abs()
                    })
                    .collect::<Vec<_>>();
                Ok(json!({"offset":alpha,"imbalance":beta,"amplitudes":outputs}))
            }
            Self::Balance {
                baseline,
                opposed,
                angles_deg,
            } => {
                if std::iter::once(baseline)
                    .chain(opposed)
                    .any(|v| !valid(v[0], 0., 1e6) || !valid(v[1], -360., 360.))
                    || !(1..=360).contains(&angles_deg.len())
                    || angles_deg
                        .iter()
                        .any(|&a| !valid(a, 0., 360.) || a == 0. || a == 180. || a == 360.)
                {
                    return Err(
                        "provide nonnegative amplitudes, phases and new angular stations".into(),
                    );
                }
                let xy = |v: [f64; 2]| {
                    let (s, c) = v[1].to_radians().sin_cos();
                    [v[0] * c, v[0] * s]
                };
                let [x, y] = xy(*baseline);
                let (a, b) = (xy(opposed[0]), xy(opposed[1]));
                let (u, v) = ((a[0] - b[0]) / 2., (a[1] - b[1]) / 2.);
                let results = angles_deg
                    .iter()
                    .map(|angle| {
                        let (s, c) = angle.to_radians().sin_cos();
                        (x + u * c - v * s).hypot(y + u * s + v * c)
                    })
                    .collect::<Vec<_>>();
                let best = results
                    .iter()
                    .enumerate()
                    .min_by(|a, b| a.1.total_cmp(b.1))
                    .unwrap()
                    .0;
                Ok(
                    json!({"amplitudes":results,"recommended_deg":(results[best]<baseline[0]).then_some(angles_deg[best])}),
                )
            }
        }
    }
}
