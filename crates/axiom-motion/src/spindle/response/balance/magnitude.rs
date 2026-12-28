//! Single-plane magnitude-only measurements. Two complex anchor responses
//! parameterize every possible linear response by one unknown phase.
use super::{C, Result, Unit, Vector, angle, valid};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingUnit {
    DisplacementMm,
    PeakToPeakUm,
    VelocityMmS,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub weight: Vector,
    pub readings: Vec<f64>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Magnitudes {
    pub rpm: f64,
    pub unit: Unit,
    pub reading_unit: ReadingUnit,
    pub absolute_error: f64,
    pub runs: Vec<Run>,
    pub target: Vector,
}
#[derive(Debug, Serialize)]
pub struct Envelope {
    pub probe: usize,
    pub pairs_checked: usize,
    pub inconsistent: bool,
    pub amplitude_range: Option<[f64; 2]>,
    /// Phase relative to the first run in the weight angle convention.
    pub relative_phase_deg: Option<f64>,
    pub half_width_deg: Option<f64>,
}
#[derive(Debug, Serialize)]
pub struct Estimate {
    pub forecasts: Vec<Envelope>,
    pub inconsistent_probes: usize,
}
type Arc = [f64; 2];

// Parameters of A + B exp(i theta), with anchor magnitude error propagated
// to an additive disk. No division by a vibration reading.
struct Circle {
    a: C,
    b: C,
    radius: f64,
}
impl Circle {
    fn at(c: C, u: f64, v: f64, error: f64) -> Self {
        let d = C(1., 0.) - c;
        Self {
            a: d * u,
            b: c * v,
            radius: (d.abs() + c.abs()) * error,
        }
    }
    fn peak_angle(&self) -> f64 {
        self.a.1.atan2(self.a.0) - self.b.1.atan2(self.b.0)
    }
    // Intersect with the bands between two level sets of |A+B exp(i theta)|.
    fn restrict(&self, arcs: &mut Vec<Arc>, observed: f64, error: f64) {
        let (x, y) = (self.a.abs(), self.b.abs());
        let min = (x - y).abs();
        let max = x + y;
        let slack = error + self.radius + 64. * f64::EPSILON * (max + observed);
        let lo = (observed - slack).max(0.);
        let hi = observed + slack;
        if lo > max || hi < min {
            arcs.clear();
            return;
        }
        if lo <= min && hi >= max {
            return;
        }
        // Half-angle form. Scaling by the larger factor first avoids
        // overflow or underflow in the squared lengths.
        let offset = |r: f64| {
            if r >= max {
                return 0.;
            }
            if r <= min {
                return PI;
            }
            let sin2 = ((max - r) / (2. * x.min(y))) * ((max + r) / (2. * x.max(y)));
            2. * sin2.clamp(0., 1.).sqrt().asin()
        };
        let near = offset(hi);
        let far = offset(lo);
        let peak = self.peak_angle().rem_euclid(TAU);
        let mut clipped: Vec<Arc> = Vec::new();
        for turn in [-TAU, 0., TAU] {
            let p = peak + turn;
            for [l, h] in [[p - far, p - near], [p + near, p + far]] {
                for &[a, b] in arcs.iter() {
                    let start = l.max(a);
                    let end = h.min(b);
                    if start <= end {
                        // Incoming arcs and periodic bands are both sorted.
                        if let Some([_, last]) = clipped.last_mut()
                            && start <= *last
                        {
                            *last = end.max(*last);
                        } else {
                            clipped.push([start, end]);
                        }
                    }
                }
            }
        }
        *arcs = clipped;
    }
    fn range(&self, arcs: &[Arc]) -> Arc {
        let (x, y) = (self.a.abs(), self.b.abs());
        let mut lo = f64::INFINITY;
        let mut hi = 0_f64;
        for &[l, h] in arcs {
            for t in [l, h] {
                let r = (self.a + self.b * C(t.cos(), t.sin())).abs();
                lo = lo.min(r);
                hi = hi.max(r);
            }
            let contains = |t: f64| (t - l).rem_euclid(TAU) <= h - l;
            if contains(self.peak_angle()) {
                hi = x + y;
            }
            if contains(self.peak_angle() + PI) {
                lo = (x - y).abs();
            }
        }
        [(lo - self.radius).max(0.), hi + self.radius]
    }
    // Remove the largest empty gap before enclosing the surviving arc.
    // A disk through the chord endpoints covers a minor arc. For a major
    // arc use the original circle. Decline directions if zero is possible.
    fn phase(&self, arcs: &[Arc]) -> Option<(f64, f64)> {
        let mut gap = 0.;
        let mut mid = 0.;
        for (j, &[_, end]) in arcs.iter().enumerate() {
            let next = arcs.get(j + 1).map_or(arcs[0][0] + TAU, |s| s[0]);
            if next - end > gap {
                gap = next - end;
                mid = (next + end) * 0.5 + PI;
            }
        }
        let half = ((TAU - gap) * 0.5).clamp(0., PI * 0.5);
        let center = self.a + self.b * C(mid.cos(), mid.sin()) * half.cos();
        let r = self.b.abs() * half.sin() + self.radius;
        (r < center.abs()).then(|| (angle(center), (r / center.abs()).asin().to_degrees()))
    }
}

impl Magnitudes {
    pub fn estimate(&self) -> Result<Estimate> {
        let runs = &self.runs;
        let n = runs.first().map_or(0, |r| r.readings.len());
        if !valid(self.rpm, 0.001, 1e6)
            || !valid(self.absolute_error, 0., 1e10)
            || !(2..=16).contains(&runs.len())
            || !(1..=8).contains(&n)
            || runs
                .iter()
                .any(|r| r.readings.len() != n || r.readings.iter().any(|&x| !valid(x, 0., 1e10)))
        {
            return Err("expected 2..16 single-plane settings, 1..8 consistent nonnegative amplitudes and a valid error limit and speed".into());
        }
        let w = runs
            .iter()
            .map(|r| r.weight.value())
            .collect::<Result<Vec<_>>>()?;
        let target = self.target.value()?;
        let scale = w
            .iter()
            .map(|z| z.abs())
            .fold(target.abs().max(1.), f64::max);
        let mut forecasts = Vec::new();
        for probe in 0..n {
            let y = |i: usize| runs[i].readings[probe];
            let mut pairs = 0;
            let mut low = 0_f64;
            let mut high = f64::INFINITY;
            let mut relative: Option<(f64, f64)> = None;
            let mut conflict = false;
            let e = self.absolute_error;
            'pairs: for i in 0..w.len() {
                for j in i + 1..w.len() {
                    let step = w[j] - w[i];
                    if step.abs() < scale * 1e-7 {
                        continue;
                    }
                    pairs += 1;
                    let circle = |weight: C| Circle::at((weight - w[i]) / step, y(i), y(j), e);
                    let mut arcs = vec![[0., TAU]];
                    for (k, &weight) in w.iter().enumerate() {
                        if k != i && k != j {
                            circle(weight).restrict(&mut arcs, y(k), e);
                            if arcs.is_empty() {
                                conflict = true;
                                break 'pairs;
                            }
                        }
                    }
                    let output = circle(target);
                    let [l, h] = output.range(&arcs);
                    low = low.max(l);
                    high = high.min(h);
                    if i == 0
                        && y(i) > e
                        && let Some(dir) = output.phase(&arcs)
                        && relative.is_none_or(|(_, width)| dir.1 < width)
                    {
                        relative = Some(dir);
                    }
                }
            }
            if pairs == 0 {
                return Err("need two sufficiently distinct weight settings".into());
            }
            // Allow for roundoff when exact, independently parameterized
            // ranges collapse to a common singleton.
            let tol = 1e-10
                * runs
                    .iter()
                    .map(|r| r.readings[probe])
                    .fold(low.max(high), f64::max);
            conflict |= low > high + tol;
            if low <= tol || conflict {
                relative = None;
            }
            forecasts.push(Envelope {
                probe,
                pairs_checked: pairs,
                inconsistent: conflict,
                amplitude_range: (!conflict).then_some([low.min(high), high.max(low)]),
                relative_phase_deg: relative.map(|p| p.0),
                half_width_deg: relative.map(|p| p.1),
            });
        }
        Ok(Estimate {
            inconsistent_probes: forecasts.iter().filter(|v| v.inconsistent).count(),
            forecasts,
        })
    }
}
