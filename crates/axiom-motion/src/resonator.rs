//! A clamped flexure, opposed disk stacks, spacer, two headed pins and stop rail.
//! The scalar search is independent of geometry construction.
use super::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::PI,
};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Blade {
    pub span_mm: f64,
    pub mass_g: f64,
    pub width_mm: f64,
    pub thickness_mm: f64,
    pub modulus_mpa: f64,
    pub bare_hz: Option<f64>,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Disk {
    pub diameter_mm: f64,
    pub thickness_mm: f64,
    pub mass_g: f64,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Design {
    pub span_mm: f64,
    pub station_mm: f64,
    pub pairs: u8,
    pub spacer_mm: f64,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub spans_mm: Vec<f64>,
    pub stations_mm: Vec<f64>,
    pub pair_counts: Vec<u8>,
    pub spacers_mm: Vec<f64>,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub target_hz: f64,
    pub band_hz: f64,
    pub tip_load_n: f64,
    pub min_gap_mm: f64,
    pub max_stress_mpa: f64,
    pub max_mass_g: f64,
    pub max_height_mm: f64,
    pub clamp_capacity_nmm: f64,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Brief {
    pub blade: Blade,
    pub disk: Disk,
    pub start: Design,
    pub catalog: Catalog,
    pub limits: Limits,
    pub grams_per_hz: f64,
    pub budget: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Failure {
    pub code: &'static str,
    pub value: f64,
    pub limit: f64,
    pub remedy: &'static str,
}
#[derive(Debug, Clone, Serialize)]
pub struct Trial {
    pub step: usize,
    pub parent: Option<usize>,
    pub edit: &'static str,
    pub design: Design,
    pub frequency_hz: f64,
    pub error_hz: f64,
    pub moving_g: f64,
    pub mass_g: f64,
    pub height_mm: f64,
    pub stress_mpa: f64,
    pub root_moment_nmm: f64,
    pub tip_mm: f64,
    pub tip_gap_mm: f64,
    pub stack_gap_mm: f64,
    pub score_g: f64,
    pub failures: Vec<Failure>,
    #[serde(skip)]
    penalty: f64,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub calibrated: bool,
    pub effective_ei_nmm2: f64,
    pub evaluated: usize,
    pub possible: usize,
    pub complete: bool,
    pub feasible: usize,
    pub rejected: BTreeMap<&'static str, usize>,
    pub baseline: Trial,
    pub trace: Vec<Trial>,
    pub selected: Option<Trial>,
    pub pareto: Vec<Trial>,
}
type Index = [usize; 4];
const BARE: f64 = 1.875104068711961;
const EDITS: [&str; 8] = [
    "shorten blade",
    "lengthen blade",
    "move stack inward",
    "move stack outward",
    "remove disk pair",
    "add disk pair",
    "lower spacer",
    "raise spacer",
];

// Fundamental root of the free-end moment/shear determinant. Use the scaled state
// [y, y'/b, y''/b², y'''/b³], with one positive point-inertia jump at x/L.
fn root(position: f64, ratio: f64) -> f64 {
    let mut lo = 0.;
    let mut hi = BARE;
    for _ in 0..46 {
        let b = (hi + lo) * 0.5;
        let kernels = |t: f64| {
            let (s, c) = t.sin_cos();
            let (sh, ch) = (t.sinh(), t.cosh());
            [
                (ch + c) * 0.5,
                (sh + s) * 0.5,
                (ch - c) * 0.5,
                (sh - s) * 0.5,
            ]
        };
        let k = kernels(b);
        let x = kernels(b * position);
        let r = kernels(b * (1. - position));
        let j = b * ratio;
        let det = (k[0] + j * r[1] * x[2]) * (k[0] + j * r[0] * x[3])
            - (k[1] + j * r[1] * x[3]) * (k[3] + j * r[0] * x[2]);
        if det > 0. {
            lo = b;
        } else {
            hi = b;
        }
    }
    (lo + hi) * 0.5
}
impl Brief {
    fn validate(&self) -> Result<(Index, Index)> {
        let c = &self.catalog;
        let mut sizes = [0; 4];
        let mut first = [0; 4];
        let b = self.blade;
        let d = self.disk;
        let lim = self.limits;
        let start = self.start;
        let sets = [
            (&c.spans_mm, start.span_mm, 50., 350.),
            (&c.stations_mm, start.station_mm, 1., 350.),
            (
                &c.pair_counts.iter().map(|&v| v as f64).collect::<Vec<_>>(),
                start.pairs as f64,
                1.,
                6.,
            ),
            (&c.spacers_mm, start.spacer_mm, 1., 25.),
        ];
        for (k, (set, initial, a, z)) in sets.into_iter().enumerate() {
            if set.len() > 128
                || set.iter().any(|x| !(a..=z).contains(x))
                || set.windows(2).any(|w| w[1] - w[0] < 0.001)
            {
                return Err("use sorted distinct catalog values within design limits".into());
            }
            sizes[k] = set.len();
            first[k] = set
                .iter()
                .position(|&x| x == initial)
                .ok_or("start must be in catalog")?;
        }
        if sizes.iter().product::<usize>() > 2048 || !(1..=2048).contains(&self.budget) {
            return Err("catalog and budget limited to 2048 candidates".into());
        }
        for (v, a, z) in [
            (b.span_mm, 50., 350.),
            (b.width_mm, 2., 10.),
            (b.thickness_mm, 0.3, 4.),
            (b.mass_g, 0.1, 500.),
            (b.modulus_mpa, 1000., 500000.),
            (b.bare_hz.unwrap_or(1.), 0.1, 10000.),
            (d.diameter_mm, 2., 10.),
            (d.thickness_mm, 0.25, 4.),
            (d.mass_g, 0.01, 5.),
            (lim.target_hz, 0.1, 10000.),
            (lim.band_hz, 0.001, lim.target_hz),
            (lim.tip_load_n, 0., 100.),
            (lim.min_gap_mm, 0.01, 20.),
            (lim.max_stress_mpa, 0.01, 5000.),
            (lim.max_mass_g, 1., 5000.),
            (lim.max_height_mm, 1., 100.),
            (lim.clamp_capacity_nmm, 0.01, 100000.),
            (self.grams_per_hz, 0., 10000.),
        ] {
            if !(a..=z).contains(&v) {
                return Err("invalid dimensions, material, load, objective or limits".into());
            }
        }
        if c.spans_mm[0] < 20. * b.thickness_mm
            || c.spans_mm[0] * b.mass_g / b.span_mm
                < 2. * d.mass_g * f64::from(*c.pair_counts.last().unwrap())
        {
            return Err("require span/thickness >= 20 and attached mass <= free blade mass".into());
        }
        Ok((first, sizes))
    }
    fn ei(&self) -> f64 {
        let b = self.blade;
        match b.bare_hz {
            Some(f) => (2. * PI * f / BARE.powi(2)).powi(2) * b.mass_g * 1e-6 * b.span_mm.powi(3),
            None => b.modulus_mpa * b.width_mm * b.thickness_mm.powi(3) / 12.,
        }
    }
    fn evaluate(
        &self,
        key: Index,
        step: usize,
        parent: Option<usize>,
        edit: &'static str,
    ) -> Trial {
        let c = &self.catalog;
        let b = self.blade;
        let d = self.disk;
        let lim = self.limits;
        let l = c.spans_mm[key[0]];
        let x = c.stations_mm[key[1]];
        let pairs = c.pair_counts[key[2]];
        let g = c.spacers_mm[key[3]];
        let design = Design {
            span_mm: l,
            station_mm: x,
            pairs,
            spacer_mm: g,
        };
        let n = f64::from(pairs);
        let t = b.thickness_mm;
        let line = b.mass_g / b.span_mm;
        let blade = l * line;
        let disks = 2. * n * d.mass_g;
        let ei = self.ei();
        // Outside-span stations are failed geometry. Boundary values give search guidance only.
        let a = x.min(l);
        let beta = root(a / l, disks / blade);
        let frequency_hz = beta.powi(2) * (ei / (blade * 1e-6 * l.powi(3))).sqrt() / (2. * PI);
        let error_hz = (frequency_hz - lim.target_hz).abs();
        let moving_g = blade + disks;
        let grip = 4. + g + t + 5.;
        let height_mm = (grip + 3.).max(1.5 + 4. + g + t + n * d.thickness_mm);
        // Analytic volumes in mm³. Two through bores in each aluminium member.
        let area = 20. * 24. - 2. * PI * 1.75f64.powi(2);
        let plates = (area * (4. + g + 5.) + (l + 4.) * 24. * 4.) * 0.00270;
        let rivets = 2. * PI * (1.5f64.powi(2) * grip + 3f64.powi(2) * 3.) * 0.00785;
        let mass_g = plates + rivets + moving_g + 20. * line;
        let score_g = mass_g + self.grams_per_hz * error_hz;
        let f = lim.tip_load_n;
        let p = disks * 0.00980665;
        let w = line * 0.00980665;
        let root_moment_nmm = f * l + p * a + w * l * l * 0.5;
        let stress_mpa = 6. * root_moment_nmm / (b.width_mm * t * t);
        let bend = |z: f64| {
            let u = z.min(a);
            let v = z.max(a);
            (f * z * z * (3. * l - z) / 6.
                + p * u * u * (3. * v - u) / 6.
                + w * z * z * (6. * l * l - 4. * l * z + z * z) / 24.)
                / ei
        };
        let tip_mm = bend(l);
        let tip_gap_mm = g - tip_mm;
        let slope = (f * l * l / 2. + p * a * a / 2. + w * l.powi(3) / 6.) / ei;
        // Bound the furthest rim even if the disk overhangs the tip.
        let stack_gap_mm = g - n * d.thickness_mm - bend(a) - slope * d.diameter_mm * 0.5;
        let mut failures = vec![];
        let mut penalty = 0.;
        let mut check = |code, value: f64, limit: f64, low: bool, remedy| {
            if if low { value < limit } else { value > limit } {
                penalty += 1. + (value - limit).abs() / limit.abs().max(0.01);
                failures.push(Failure {
                    code,
                    value,
                    limit,
                    remedy,
                });
            }
        };
        check(
            "CLAMP_OVERLAP",
            x,
            d.diameter_mm / 2. + 0.5,
            true,
            "move stack outward",
        );
        check(
            "TIP_OVERHANG",
            x,
            l - 0.3 * d.diameter_mm,
            false,
            "move stack inward",
        );
        check(
            "LOW_HZ",
            frequency_hz,
            lim.target_hz - lim.band_hz,
            true,
            "shorten blade",
        );
        check(
            "HIGH_HZ",
            frequency_hz,
            lim.target_hz + lim.band_hz,
            false,
            "lengthen blade",
        );
        check("TIP_GAP", tip_gap_mm, lim.min_gap_mm, true, "raise spacer");
        check(
            "STACK_GAP",
            stack_gap_mm,
            lim.min_gap_mm,
            true,
            "raise spacer",
        );
        check(
            "ROOT_STRESS",
            stress_mpa,
            lim.max_stress_mpa,
            false,
            "shorten blade",
        );
        check(
            "CLAMP_MOMENT",
            root_moment_nmm,
            lim.clamp_capacity_nmm,
            false,
            "shorten blade",
        );
        check("LARGE_DEFLECTION", tip_mm, l * 0.05, false, "shorten blade");
        check("MASS", mass_g, lim.max_mass_g, false, "lower spacer");
        check(
            "HEIGHT",
            height_mm,
            lim.max_height_mm,
            false,
            "lower spacer",
        );
        Trial {
            step,
            parent,
            edit,
            design,
            frequency_hz,
            error_hz,
            moving_g,
            mass_g,
            height_mm,
            stress_mpa,
            root_moment_nmm,
            tip_mm,
            tip_gap_mm,
            stack_gap_mm,
            score_g,
            failures,
            penalty,
        }
    }

    pub fn search(&self) -> Result<Report> {
        let (first, sizes) = self.validate()?;
        let possible = sizes.iter().product();
        let mut seen = BTreeSet::from([first]);
        let mut trials = vec![self.evaluate(first, 0, None, "start")];
        let mut open = vec![(0, first)];
        let rank = |a: &Trial, b: &Trial| {
            a.penalty
                .total_cmp(&b.penalty)
                .then(a.score_g.total_cmp(&b.score_g))
                .then(a.error_hz.total_cmp(&b.error_hz))
                .then(a.step.cmp(&b.step))
        };
        // Expand an actual diagnosed state at a time. Keep fallback edits available so
        // conflicting constraints or a local minimum cannot disconnect the catalog.
        let cap = self.budget.min(possible);
        while trials.len() < cap && !open.is_empty() {
            let i = (0..open.len())
                .min_by(|&a, &b| rank(&trials[open[a].0], &trials[open[b].0]))
                .unwrap();
            let (parent, index) = open.swap_remove(i);
            let mut order = [0, 1, 2, 3, 4, 5, 6, 7];
            order.sort_by_key(|&k| {
                trials[parent]
                    .failures
                    .iter()
                    .position(|f| f.remedy == EDITS[k])
                    .unwrap_or(usize::MAX)
            });
            for edit in order {
                if trials.len() == cap {
                    break;
                }
                let axis = edit / 2;
                let mut key = index;
                if edit % 2 == 0 {
                    if key[axis] == 0 {
                        continue;
                    }
                    key[axis] -= 1;
                } else {
                    key[axis] += 1;
                    if key[axis] >= sizes[axis] {
                        continue;
                    }
                }
                if seen.insert(key) {
                    let step = trials.len();
                    trials.push(self.evaluate(key, step, Some(parent), EDITS[edit]));
                    open.push((step, key));
                }
            }
        }
        let mut rejected = BTreeMap::new();
        for trial in &trials {
            for f in &trial.failures {
                *rejected.entry(f.code).or_default() += 1;
            }
        }
        let mut viable = trials
            .iter()
            .filter(|v| v.failures.is_empty())
            .collect::<Vec<_>>();
        let feasible = viable.len();
        viable.sort_by(|a, b| {
            a.mass_g
                .total_cmp(&b.mass_g)
                .then(a.error_hz.total_cmp(&b.error_hz))
                .then(a.step.cmp(&b.step))
        });
        let mut low = f64::INFINITY;
        let mut pareto = vec![];
        for v in viable {
            if v.error_hz < low {
                low = v.error_hz;
                pareto.push(v.clone());
            }
        }
        let selected = pareto.iter().min_by(|a, b| rank(a, b)).cloned();
        let best = selected
            .as_ref()
            .unwrap_or_else(|| trials.iter().min_by(|a, b| rank(a, b)).unwrap());
        let mut trace = vec![best.clone()];
        while let Some(parent) = trace.last().unwrap().parent {
            trace.push(trials[parent].clone());
        }
        trace.reverse();
        Ok(Report {
            calibrated: self.blade.bare_hz.is_some(),
            effective_ei_nmm2: self.ei(),
            evaluated: trials.len(),
            possible,
            complete: trials.len() == possible,
            feasible,
            rejected,
            baseline: trials[0].clone(),
            trace,
            selected,
            pareto,
        })
    }
}
