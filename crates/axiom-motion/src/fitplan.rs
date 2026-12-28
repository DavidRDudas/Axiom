//! Bounded planning of an unloaded, round through fit. No mesh or target test signals.
use super::{
    Result,
    breakaway::{Breakaway, Elastic, Loading, Ranges, Support},
};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Friction {
    Specified {
        nominal: f64,
        limits: [f64; 2],
    },
    Prior {
        source: String,
        target: String,
        length_mm: f64,
        pairs: Vec<[f64; 2]>,
    },
}
#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Grid {
    pub lengths_mm: [u32; 2],
    pub overlaps_um: [u32; 2],
    pub min_release_n: f64,
    pub max_release_n: f64,
    pub max_rest_mpa: f64,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub diameter_mm: f64,
    pub outer_mm: f64,
    pub shaft: Elastic,
    pub hub: Elastic,
    pub length_mm: f64,
    pub overlap_um: f64,
    pub tolerance_um: f64,
    pub seating_um: [f64; 2],
    pub friction: Friction,
    pub loading: Loading,
    pub support: Support,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<Grid>,
}

#[derive(Serialize)]
pub struct Candidate {
    pub length_mm: f64,
    pub overlap_um: f64,
    pub net_um: [f64; 2],
    pub release_n: f64,
    pub release_range_n: [f64; 2],
    pub max_rest_mpa: f64,
    pub shaft_stress_bound_mpa: f64,
    pub hub_stress_bound_mpa: f64,
    pub issues: Vec<&'static str>,
}
#[derive(Serialize)]
pub struct Report {
    pub baseline: Candidate,
    pub selected: Option<Candidate>,
    pub evaluated: usize,
    pub feasible: usize,
    pub rejected: std::collections::BTreeMap<&'static str, usize>,
    pub nominal_friction: f64,
    pub friction_limits: [f64; 2],
    pub references: usize,
    pub warnings: Vec<&'static str>,
}
impl Plan {
    fn model(&self, length_mm: f64, effective_um: f64, friction: f64) -> Breakaway {
        Breakaway {
            diameter_mm: self.diameter_mm,
            outer_mm: self.outer_mm,
            length_mm,
            effective_um,
            friction,
            shaft: self.shaft,
            hub: self.hub,
            loading: self.loading,
            support: self.support,
            ranges: None,
        }
    }
    fn coefficients(&self) -> Result<(f64, [f64; 2], usize)> {
        match &self.friction {
            Friction::Specified {
                nominal,
                limits: [a, b],
            } => {
                if !(0.0..=2.).contains(a) || !(*a..=2.).contains(b) || !(*a..=*b).contains(nominal)
                {
                    return Err("friction must be in [0,2] within the stated limits".into());
                }
                Ok((*nominal, [*a, *b], 0))
            }
            Friction::Prior {
                source,
                target,
                length_mm,
                pairs,
            } => {
                if source.trim().is_empty()
                    || target.trim().is_empty()
                    || source.len() > 96
                    || target.len() > 96
                    || source.trim().eq_ignore_ascii_case(target.trim())
                    || !(3..=128).contains(&pairs.len())
                {
                    return Err("use distinct source and target groups and 3 to 128 prior [net micrometres, N] rows".into());
                }
                let mut ratios = Vec::new();
                for &[u, f] in pairs {
                    if !(0.001..=1e12).contains(&f) || u <= 0. {
                        return Err("each prior test needs positive net overlap and force".into());
                    }
                    // Monotone closed form for this fixture. Never use the target to fit friction.
                    let force = |m| self.model(*length_mm, u, m).predict().map(|p| p.force_n);
                    let (mut lo, mut hi) = (0., 2.);
                    if force(hi)? < f {
                        return Err("prior reading outside the supported friction range".into());
                    }
                    for _ in 0..52 {
                        let mid = (lo + hi) * 0.5;
                        if force(mid)? < f { lo = mid } else { hi = mid }
                    }
                    ratios.push(0.5 * (lo + hi));
                }
                ratios.sort_by(f64::total_cmp);
                let n = ratios.len();
                Ok((
                    (ratios[(n - 1) / 2] + ratios[n / 2]) * 0.5,
                    [ratios[0], ratios[n - 1]],
                    n,
                ))
            }
        }
    }

    fn evaluate(&self, length: f64, overlap: f64, mu: f64, limits: [f64; 2]) -> Result<Candidate> {
        if !(0.0..=20. * self.diameter_mm).contains(&(overlap + self.tolerance_um)) || overlap < 0.
        {
            return Err(
                "use nonnegative overlaps with maximum gross interference at most 2% of diameter"
                    .into(),
            );
        }
        let [a, b] = self.seating_um;
        let net = [
            (overlap - self.tolerance_um - b).max(0.),
            (overlap + self.tolerance_um - a).max(0.),
        ];
        let mut joint = self.model(length, (overlap - 0.5 * (a + b)).max(0.), mu);
        joint.ranges = Some(Ranges {
            effective_um: net,
            friction: limits,
        });
        let p = joint.predict()?;
        let range = p.force_range_n.ok_or("missing force range")?;
        let pressure = self.model(length, net[1], 0.).predict()?.uniform_mpa;
        // Bound the entire coupled stress path by the triangle inequality.
        let d = self.diameter_mm;
        let sa = PI * d * d / 4.;
        let ha = PI * (self.outer_mm * self.outer_mm - d * d) / 4.;
        let h = 1. + 2. * sa / ha;
        let (s, y) = (self.shaft, self.hub);
        let c = (1. - s.poisson) / s.modulus_mpa + (h + y.poisson) / y.modulus_mpa;
        let peak = pressure
            + (s.poisson.abs() / (sa * s.modulus_mpa) + y.poisson.abs() / (ha * y.modulus_mpa))
                * range[1]
                / c;
        let shear = 3f64.sqrt() * limits[1] * peak;
        let shaft = peak + range[1] / sa + shear;
        let hub = (h * h + h + 1.).sqrt() * peak + range[1] / ha + shear;
        let mut issues = vec![];
        if net[0] <= 0. {
            issues.push("LOSS_OF_FIT");
        }
        if s.yield_mpa.is_some_and(|v| shaft >= v) {
            issues.push("SHAFT_STRESS_SCREEN");
        }
        if y.yield_mpa.is_some_and(|v| hub >= v) {
            issues.push("HUB_STRESS_SCREEN");
        }
        if let Some(g) = self.search {
            if range[0] < g.min_release_n {
                issues.push("LOW_RELEASE");
            }
            if range[1] > g.max_release_n {
                issues.push("HIGH_RELEASE");
            }
            if pressure > g.max_rest_mpa {
                issues.push("HIGH_REST_PRESSURE");
            }
        }
        Ok(Candidate {
            length_mm: length,
            overlap_um: overlap,
            net_um: net,
            release_n: p.force_n,
            release_range_n: range,
            max_rest_mpa: pressure,
            shaft_stress_bound_mpa: shaft,
            hub_stress_bound_mpa: hub,
            issues,
        })
    }
    pub fn run(&self) -> Result<Report> {
        self.model(self.length_mm, 0., 0.).predict()?;
        let [a, b] = self.seating_um;
        if !(0.0..=20. * self.diameter_mm).contains(&self.tolerance_um)
            || !(0.0..=20. * self.diameter_mm).contains(&a)
            || !(a..=20. * self.diameter_mm).contains(&b)
        {
            return Err("invalid tolerance or seating range".into());
        }
        let (mu, limits, n) = self.coefficients()?;
        let baseline = self.evaluate(self.length_mm, self.overlap_um, mu, limits)?;
        let mut warnings = vec!["CONDITIONAL_ELASTIC_MODEL"];
        if n > 0 {
            warnings.push("EMPIRICAL_FRICTION_SPAN");
        }
        if self.shaft.yield_mpa.is_none() || self.hub.yield_mpa.is_none() {
            warnings.push("INCOMPLETE_STRESS_SCREEN");
        }
        let mut out = Report {
            baseline,
            selected: None,
            evaluated: 0,
            feasible: 0,
            rejected: Default::default(),
            nominal_friction: mu,
            friction_limits: limits,
            references: n,
            warnings,
        };
        if let Some(g) = self.search {
            let ([l, r], [u, v]) = (g.lengths_mm, g.overlaps_um);
            if l == 0
                || u == 0
                || r < l
                || v < u
                || r > 10000
                || f64::from(v) + self.tolerance_um > 20. * self.diameter_mm
                || (u64::from(r - l) + 1) * (u64::from(v - u) + 1) > 4096
                || !(0.001..=1e12).contains(&g.min_release_n)
                || !(g.min_release_n..=1e12).contains(&g.max_release_n)
                || !(0.001..=1e5).contains(&g.max_rest_mpa)
            {
                return Err("invalid limits or grid, use at most 4096 positive whole-mm by whole-micrometre candidates".into());
            }
            if self.shaft.yield_mpa.is_none() || self.hub.yield_mpa.is_none() {
                return Err("automatic sizing needs both material yield screens".into());
            }
            let slack = |c: &Candidate| {
                (c.release_range_n[0] - g.min_release_n).min(g.max_release_n - c.release_range_n[1])
            };
            for length in l..=r {
                for overlap in u..=v {
                    let point = self.evaluate(length.into(), overlap.into(), mu, limits)?;
                    out.evaluated += 1;
                    for &issue in &point.issues {
                        *out.rejected.entry(issue).or_default() += 1;
                    }
                    if !point.issues.is_empty() {
                        continue;
                    }
                    out.feasible += 1;
                    if out.selected.as_ref().is_none_or(|p| {
                        point.length_mm < p.length_mm
                            || point.length_mm == p.length_mm && slack(&point) > slack(p)
                    }) {
                        out.selected = Some(point);
                    }
                }
            }
            if out.selected.is_none() {
                out.warnings.push("NO_FEASIBLE_GRID_POINT");
            }
        }
        Ok(out)
    }
}
