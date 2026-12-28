//! Adaptive pairwise clearance screens. A failed work budget never returns a passing result.
use super::*;
use axiom_geometry::{Bvh, Mesh, Proximity};
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub start_s: f64,
    pub end_s: f64,
    pub steps: usize,
    #[serde(default)]
    pub max_depth: usize,
    pub groups: Vec<Group>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub left: Vec<String>,
    pub right: Vec<String>,
    pub minimum_m: f64,
}
impl Plan {
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() > 65536 {
            return Err("interval plan exceeds 64 KiB".into());
        }
        serde_json::from_str(text).map_err(|e| format!("invalid check JSON: {e}"))
    }
}
#[derive(Debug, Serialize, PartialEq, Eq, Copy, Clone)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Clear,
    Unresolved,
    Violation,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub verdict: Verdict,
    pub start_s: f64,
    pub end_s: f64,
    pub steps: usize,
    pub step_s: f64,
    pub max_depth: usize,
    pub pair_samples: usize,
    pub work: usize,
    pub budget: usize,
    pub pairs: Vec<PairReport>,
}
#[derive(Debug, Serialize)]
pub struct PairReport {
    pub a: String,
    pub b: String,
    pub minimum_m: f64,
    pub verdict: Verdict,
    pub relative_speed_bound_m_s: f64,
    pub interval_lower_bound_m: f64,
    pub samples: usize,
    pub unresolved_spans: usize,
    pub first_unresolved_s: Option<[f64; 2]>,
    pub first_observed_violation_s: Option<f64>,
    pub witness_time_s: f64,
    pub closest: Proximity,
}
struct Meter {
    remaining: usize,
    samples: usize,
}
impl Meter {
    fn spend(&mut self, n: usize) -> Result<()> {
        self.remaining = self
            .remaining
            .checked_sub(n)
            .ok_or("motion work budget exhausted")?;
        Ok(())
    }
}
#[derive(Clone, Copy)]
struct Sample {
    time: f64,
    distance: f64,
}
struct Query<'a> {
    timeline: &'a Timeline<'a>,
    ids: [usize; 2],
    required: f64,
    speed: f64,
    guard: f64,
}
impl Query<'_> {
    fn measure(&self, t: f64, meter: &mut Meter) -> Result<Proximity> {
        if meter.samples >= 1_000_000 {
            return Err("motion exceeds one million pair samples".into());
        }
        meter.samples += 1;
        meter.spend(self.timeline.joints.len() + 1)?;
        let frames = self.timeline.frames(t)?;
        let posed = |i: usize, meter: &mut Meter| -> Result<Mesh> {
            let m = &self.timeline.parts[i].mesh;
            meter.spend(m.positions().len() + m.triangles().len())?;
            if let Some(k) = self.timeline.owner[i] {
                let out = m.transformed(frames[k])?;
                if !out.inspect().passes_basic_checks {
                    return Err(format!("invalid transformed solid at {t} s"));
                }
                Ok(out)
            } else {
                Ok(m.clone())
            }
        };
        let a = posed(self.ids[0], meter)?;
        let b = posed(self.ids[1], meter)?;
        let q = Bvh::new(&a).proximity(&Bvh::new(&b), meter.remaining)?;
        meter.spend(q.work)?;
        Ok(q)
    }
    fn run(&self, plan: &Plan, meter: &mut Meter) -> Result<PairReport> {
        let mut first = None::<f64>;
        let mut best = None::<(f64, Proximity)>;
        let initial = meter.samples;
        let mut sample = |time: f64| -> Result<Sample> {
            let q = self.measure(time, meter)?;
            let distance = q.solid_distance_m;
            if distance < self.required {
                first = Some(first.map_or(time, |old| time.min(old)));
            }
            if best
                .as_ref()
                .is_none_or(|(t, b)| (distance, time) < (b.solid_distance_m, *t))
            {
                best = Some((time, q));
            }
            Ok(Sample { time, distance })
        };
        let mut prev = sample(plan.start_s)?;
        let mut lower = f64::INFINITY;
        let mut unresolved = 0;
        let mut span = None;
        let mut stack = vec![];
        for i in 1..=plan.steps {
            let t = if i == plan.steps {
                plan.end_s
            } else {
                plan.start_s + (plan.end_s - plan.start_s) * (i as f64 / plan.steps as f64)
            };
            if t <= prev.time {
                return Err("sample times collapse at f64 precision".into());
            }
            let next = sample(t)?;
            stack.push((prev, next, 0));
            prev = next;
            while let Some((a, b, depth)) = stack.pop() {
                // Every instant is within half a span of one of its endpoints.
                let observed = a.distance.min(b.distance);
                let bound =
                    (observed - self.speed * ((b.time - a.time) * 0.5) - self.guard).max(0.);
                if observed >= self.required && bound < self.required {
                    let mid = a.time + (b.time - a.time) * 0.5;
                    if depth < plan.max_depth && mid > a.time && mid < b.time {
                        let m = sample(mid)?;
                        stack.push((m, b, depth + 1));
                        stack.push((a, m, depth + 1));
                        continue;
                    }
                    unresolved += 1;
                    span.get_or_insert([a.time, b.time]);
                }
                lower = lower.min(bound);
            }
        }
        let (witness_time_s, closest) = best.unwrap();
        let [a, b] = self.ids.map(|i| self.timeline.parts[i].name.clone());
        Ok(PairReport {
            a,
            b,
            minimum_m: self.required,
            verdict: if first.is_some() {
                Verdict::Violation
            } else if unresolved > 0 {
                Verdict::Unresolved
            } else {
                Verdict::Clear
            },
            relative_speed_bound_m_s: self.speed,
            interval_lower_bound_m: lower,
            samples: meter.samples - initial,
            unresolved_spans: unresolved,
            first_unresolved_s: span,
            first_observed_violation_s: first,
            witness_time_s,
            closest,
        })
    }
}

impl Timeline<'_> {
    /// Check selected closed mesh pairs over an inclusive interval on the solved f64 model.
    pub fn check(&self, plan: &Plan, budget: usize) -> Result<Report> {
        if !(plan.start_s >= 0. && plan.start_s < plan.end_s && plan.end_s <= self.duration)
            || !(1..=65536).contains(&plan.steps)
            || plan.max_depth > 16
            || plan.groups.is_empty()
        {
            return Err("expected a positive interval inside the clip, 1..65536 steps, 0..16 refinements and nonempty groups".into());
        }
        let ids: BTreeMap<_, _> = self
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| (p.name.as_str(), i))
            .collect();
        let mut seen = BTreeSet::new();
        let mut entries = vec![];
        for g in &plan.groups {
            if !g.minimum_m.is_finite()
                || g.minimum_m <= 1e-9
                || g.left.is_empty()
                || g.right.is_empty()
            {
                return Err(
                    "each check needs two sets of parts and a finite clearance above 1 nm".into(),
                );
            }
            for a in &g.left {
                for b in &g.right {
                    let [Some(&i), Some(&j)] = [ids.get(a.as_str()), ids.get(b.as_str())] else {
                        return Err(format!("unknown part in '{a}', '{b}'"));
                    };
                    if i == j || !seen.insert((i.min(j), i.max(j))) {
                        return Err(format!("self pair or duplicate '{a}', '{b}'"));
                    }
                    if seen.len() > 256 || seen.len() * (plan.steps + 1) > 1_000_000 {
                        return Err("maximum 256 pairs and one million pair samples".into());
                    }
                    entries.push(([i, j], g.minimum_m));
                }
            }
        }
        let mut meter = Meter {
            remaining: budget,
            samples: 0,
        };
        let mut rates = BTreeMap::new();
        let mut scale = 1f64;
        for (indices, _) in &entries {
            for &i in indices {
                if rates.contains_key(&i) {
                    continue;
                }
                if self.skin(&self.parts[i].name).is_some() {
                    return Err(
                        "rigid interval bounds exclude skinned parts, validate individual poses"
                            .into(),
                    );
                }
                let m = &self.parts[i].mesh;
                meter.spend(m.triangles().len() + m.positions().len())?;
                if !m.inspect().passes_basic_checks {
                    return Err(format!("expected closed solid '{}'", self.parts[i].name));
                }
                m.check_intersections()?;
                let b = m.bounds().ok_or("empty collision solid")?;
                scale = scale.max(b.min.abs().max(b.max.abs()).max_element());
                rates.insert(i, self.speed_bound(i));
            }
        }
        for j in &self.joints {
            scale = scale.max(j.origin.abs().max_element());
            if j.kind == Kind::Slider {
                scale += j.extent;
            }
        }
        let guard = 1e-9 + scale * f64::EPSILON * 128. * (self.joints.len() + 1) as f64;
        let mut pairs = vec![];
        let mut verdict = Verdict::Clear;
        for (ids, required) in entries {
            let speed = rates[&ids[0]] + rates[&ids[1]];
            if !speed.is_finite() {
                return Err("unrepresentable speed bound".into());
            }
            let q = Query {
                timeline: self,
                ids,
                required,
                speed,
                guard,
            };
            let p = q.run(plan, &mut meter).map_err(|e| {
                format!(
                    "{} / {}: {e}",
                    self.parts[ids[0]].name, self.parts[ids[1]].name
                )
            })?;
            if p.verdict == Verdict::Violation || verdict == Verdict::Clear {
                verdict = p.verdict;
            }
            pairs.push(p);
        }
        Ok(Report {
            verdict,
            start_s: plan.start_s,
            end_s: plan.end_s,
            steps: plan.steps,
            step_s: (plan.end_s - plan.start_s) / plan.steps as f64,
            max_depth: plan.max_depth,
            pair_samples: meter.samples,
            budget,
            work: budget - meter.remaining,
            pairs,
        })
    }
}
