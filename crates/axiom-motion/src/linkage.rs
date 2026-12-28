//! Grounded planar loops in dependency order. Only the driver is authored.
//! Derived channels are baked for GLB and recomputed analytically at play time.
use super::*;
use axiom_constraints::linkage::{ClosureError, PlanarLoop, SliderLoop, Transmission, YokeLoop};
use axiom_geometry::Point2;

#[derive(Clone, Debug, serde::Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Linkage {
    pub input: String,
    pub coupler: String,
    pub output: String,
    /// Output pin part, or the centred slotted carriage for a Scotch yoke.
    pub pin: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scotch_yoke: bool,
}

pub(super) struct Bound {
    pub(super) input: usize,
    pub(super) coupler: usize,
    pub(super) output: usize,
    pub(super) model: Mechanism,
}

pub(super) enum Mechanism {
    Rocker(PlanarLoop),
    Slide(SliderLoop),
    Yoke(YokeLoop),
}
impl Mechanism {
    fn values(
        &self,
        drive_deg: f64,
        reference: [f64; 2],
    ) -> std::result::Result<[f64; 2], ClosureError> {
        let drive = drive_deg.to_radians();
        let [rod, out] = match self {
            Self::Rocker(m) => m.changes(drive)?,
            Self::Slide(m) => m.changes(drive)?,
            Self::Yoke(m) => m.changes(drive)?,
        };
        let output = match self {
            Self::Rocker(_) => nearest(out.to_degrees(), reference[1]),
            Self::Slide(_) | Self::Yoke(_) => out,
        };
        Ok([nearest(rod.to_degrees(), reference[0]), output])
    }
    fn rates(
        &self,
        drive: f64,
        speed: f64,
        dt: f64,
    ) -> std::result::Result<[f64; 2], ClosureError> {
        let span = (dt * speed).to_radians();
        let a = drive.to_radians();
        match self {
            Self::Rocker(m) => Ok(m.gains(a, span)?.map(|v| speed * v)),
            Self::Yoke(m) => Ok([speed, m.radius * speed.to_radians()]),
            Self::Slide(m) => {
                let [g, k] = m.gains(a, span)?;
                Ok([g * speed, k * speed.to_radians()])
            }
        }
    }
    pub(super) fn transmission(
        &self,
        drive: f64,
    ) -> std::result::Result<Transmission, ClosureError> {
        match self {
            Self::Rocker(m) => m.transmission(drive),
            Self::Slide(m) => m.transmission(drive),
            Self::Yoke(m) => Ok(m.transmission(drive)),
        }
    }
}

fn nearest(angle: f64, reference: f64) -> f64 {
    angle + 360. * ((reference - angle) / 360.).round()
}

impl Timeline<'_> {
    pub fn linkage_count(&self) -> usize {
        self.loops.len()
    }

    /// Local hinge degrees and slider metres, in joint order. The unwrapped
    /// channel selects a turn only. Its interpolated angle never drives a loop.
    pub fn joint_values(&self, t: f64) -> Result<Vec<f64>> {
        if !(0.0..=self.duration).contains(&t) {
            return Err(format!("time must lie in [0, {}] seconds", self.duration));
        }
        let mut values: Vec<_> = self.joints.iter().map(|j| j.at(t)).collect();
        for l in &self.loops {
            let changes = l
                .model
                .values(values[l.input], [values[l.coupler], values[l.output]])
                .map_err(|e| format!("linkage '{}' at {t} s: {e:?}", self.joints[l.output].name))?;
            for (i, delta) in [l.coupler, l.output].into_iter().zip(changes) {
                values[i] = delta;
            }
        }
        Ok(values)
    }

    pub(super) fn bind_linkages(
        &mut self,
        clip: &Clip,
        indices: &BTreeMap<&str, usize>,
        parts: &BTreeMap<&str, usize>,
        mut budget: usize,
    ) -> Result<()> {
        let joint = |name: &str| {
            indices
                .get(name)
                .copied()
                .ok_or_else(|| format!("missing linkage joint '{name}'"))
        };
        let mut bounds = BTreeMap::<usize, Vec<f64>>::new();
        for l in &clip.linkages {
            let [input, coupler, output] =
                [joint(&l.input)?, joint(&l.coupler)?, joint(&l.output)?];
            let [a, b, c] = [input, coupler, output].map(|i| &self.joints[i]);
            if input == output
                || input == coupler
                || coupler == output
                || a.keys.is_empty()
                || !b.keys.is_empty()
                || !c.keys.is_empty()
            {
                return Err(format!(
                    "linkage '{}' needs a preceding input and two distinct unsolved joints",
                    l.output
                ));
            }
            if a.parent.is_some()
                || b.parent != Some(input)
                || c.parent.is_some()
                || a.kind != Kind::Hinge
                || a.axis != b.axis
                || b.kind != Kind::Hinge
                || c.kind == Kind::Hinge && a.axis != c.axis
                || c.kind == Kind::Slider && a.axis.dot(c.axis).abs() > 1e-13
                || a.keys[0][1] != 0.
            {
                return Err(format!(
                    "linkage '{}' needs a grounded input, aligned child coupler, aligned grounded hinge or perpendicular slider and zero initial drive",
                    l.output
                ));
            }
            let pin = *parts
                .get(l.pin.as_str())
                .ok_or_else(|| format!("missing linkage pin '{}'", l.pin))?;
            let pivot = |i: usize| parts[clip.tracks[i].pivot_part.as_str()];
            let fixed =
                |p: usize| self.owner[p].is_none() && self.skin(&self.parts[p].name).is_none();
            if !fixed(pivot(input))
                || !fixed(pivot(output))
                || self.owner[pivot(coupler)] != Some(input)
                || self.owner[pin] != Some(output)
            {
                return Err(format!(
                    "linkage '{}' requires stationary bases and a pin on each moving arm",
                    l.output
                ));
            }
            let p = self.parts[pin].mesh.bounds().ok_or("empty linkage pin")?;
            let base = c.origin - a.origin;
            let x = if c.kind == Kind::Slider {
                c.axis
            } else {
                (base - a.axis * a.axis.dot(base))
                    .try_normalize()
                    .ok_or("coincident ground axes")?
            };
            let y = a.axis.cross(x);
            let project = |point: V| {
                let v = point - a.origin;
                Point2::new(v.dot(x), v.dot(y))
            };
            let tip = project(b.origin);
            let end = project((p.min + p.max) * 0.5);
            let model = match c.kind {
                Kind::Hinge if l.scotch_yoke => {
                    return Err("Scotch yoke output must be a grounded slider".into());
                }
                Kind::Slider if l.scotch_yoke => {
                    if b.members.len() != 1 {
                        return Err("Scotch yoke needs one sliding block".into());
                    }
                    let block = self.parts[parts[b.members[0].as_str()]]
                        .mesh
                        .bounds()
                        .ok_or("empty sliding block")?;
                    YokeLoop::from_rest(tip, project((block.min + block.max) * 0.5), end)
                        .map(Mechanism::Yoke)
                }
                Kind::Hinge => PlanarLoop::from_rest(base.dot(x), tip, end).map(Mechanism::Rocker),
                Kind::Slider => SliderLoop::from_rest(tip, end).map(Mechanism::Slide),
            }
            .map_err(|e| format!("linkage '{}' rest pose: {e:?}", l.output))?;
            budget = budget
                .checked_sub(2 * a.keys.len())
                .ok_or("motion exceeds 16384 expanded keys")?;
            let mut keys = [Vec::new(), Vec::new()];
            let mut peak = [0_f64; 2];
            let mut output_rates = Vec::with_capacity(a.keys.len() - 1);
            let mut last = [0.; 2];
            let mut extent = 0_f64;
            for (k, &[t, angle]) in a.keys.iter().enumerate() {
                last = model
                    .values(angle, last)
                    .map_err(|e| format!("linkage '{}' at {t} s: {e:?}", l.output))?;
                for j in 0..2 {
                    if !last[j].is_finite() || last[j].abs() > 1e7 {
                        return Err(format!("unrepresentable linkage value on '{}'", l.output));
                    }
                    keys[j].push([t, last[j]]);
                }
                if let Some(&[end, next]) = a.keys.get(k + 1) {
                    let dt = end - t;
                    let speed = bounds
                        .get(&input)
                        .map_or_else(|| (next - angle).abs() / dt, |v| v[k]);
                    let rates = model.rates(angle, speed, dt).map_err(|e| {
                        format!(
                            "linkage '{}' cannot bound span {t}..{end} s: {e:?}",
                            l.output
                        )
                    })?;
                    extent = extent.max(last[1].abs() + rates[1] * dt);
                    for j in 0..2 {
                        if !rates[j].is_finite()
                            || (j == 0 || c.kind == Kind::Hinge) && rates[j] * dt > 90.
                        {
                            return Err(format!(
                                "linkage '{}' needs finer drive keys near {t} s",
                                l.output
                            ));
                        }
                        peak[j] = peak[j].max(rates[j]);
                    }
                    output_rates.push(rates[1]);
                }
            }
            for (j, channel) in keys.into_iter().enumerate() {
                let target = &mut self.joints[[coupler, output][j]];
                target.keys = channel;
                target.rate = peak[j];
            }
            bounds.insert(output, output_rates);
            self.joints[output].extent = extent;
            self.loops.push(Bound {
                input,
                coupler,
                output,
                model,
            });
        }
        Ok(())
    }
}
