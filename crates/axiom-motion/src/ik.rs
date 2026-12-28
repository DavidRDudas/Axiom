//! Bounded position-only IK. Traverse the effector's ancestors from tip to root.
use super::*;
use serde::Serialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    pub rig: Clip,
    pub effector_part: String,
    pub targets: Vec<(f64, [f64; 3])>,
    pub iterations: usize,
    pub tolerance_m: f64,
}
#[derive(Debug, Serialize)]
pub struct Target {
    pub time_s: f64,
    pub requested_m: V,
    pub achieved_m: V,
    pub residual_m: f64,
    pub iterations: usize,
}
impl Reach {
    pub fn solve(&self, parts: &[Part]) -> Result<(Clip, Vec<Target>)> {
        if !self.rig.linkages.is_empty() {
            return Err("serial IK does not support closed linkage loops".into());
        }
        let tl = self.rig.bind(parts)?;
        if !(2..=512).contains(&self.targets.len())
            || self.targets[0].0 != 0.
            || self
                .targets
                .windows(2)
                .any(|p| p[0].0 as f32 >= p[1].0 as f32)
            || self.targets.iter().any(|(t, p)| {
                !t.is_finite()
                    || *t > 1e7
                    || !V::from(*p).is_finite()
                    || V::from(*p).abs().max_element() > 1e7
            })
            || !(1..=2048).contains(&self.iterations)
            || !(1e-10..=1.).contains(&self.tolerance_m)
        {
            return Err("IK needs 2..512 increasing targets starting at zero, 1..2048 iterations and tolerance 1e-10..1 m".into());
        }
        let index = parts
            .iter()
            .position(|p| p.name == self.effector_part)
            .ok_or("missing effector part")?;
        let tip = tl.owner[index].ok_or("effector must be a rigid bone member")?;
        let bounds = parts[index].mesh.bounds().ok_or("empty effector")?;
        let point = (bounds.min + bounds.max) * 0.5;
        let mut chain = vec![];
        let mut next = Some(tip);
        while let Some(i) = next {
            chain.push(i);
            next = tl.joints[i].parent;
        }
        if chain.len() * self.targets.len() * self.iterations > 2_000_000
            || chain.len() * self.targets.len() > 16384
        {
            return Err("IK exceeds two million joint updates or 16384 keys".into());
        }
        let mut clip = self.rig.clone();
        let mut q: Vec<_> = tl.joints.iter().map(|j| j.at(0.)).collect();
        for &i in &chain {
            clip.tracks[i].keys.clear()
        }
        let mut parents = vec![Transform::IDENTITY; tl.joints.len()];
        let mut results = vec![];
        let forward = |q: &[f64], parents: &mut [Transform]| {
            let mut frame = Transform::IDENTITY;
            for &i in chain.iter().rev() {
                parents[i] = frame;
                frame *= tl.joints[i].local_value(q[i]);
            }
            frame.transform_point3(point)
        };
        for &(time, xyz) in &self.targets {
            let goal = V::from(xyz);
            let mut pos = forward(&q, &mut parents);
            let mut used = 0;
            while used < self.iterations && pos.distance(goal) > self.tolerance_m {
                used += 1;
                // Ancestors have not moved yet in this pass. Update the tip in world space.
                for &i in &chain {
                    let joint = &tl.joints[i];
                    let axis = parents[i].transform_vector3(joint.axis).normalize();
                    let center = parents[i].transform_point3(joint.origin);
                    let change = match joint.kind {
                        Kind::Slider => axis.dot(goal - pos),
                        Kind::Hinge => {
                            let project = |x: V| (x - center) - axis * axis.dot(x - center);
                            let a = project(pos);
                            let b = project(goal);
                            if a.length_squared().min(b.length_squared()) < 1e-26 {
                                continue;
                            }
                            axis.dot(a.cross(b)).atan2(a.dot(b)).to_degrees()
                        }
                    };
                    let [lo, hi] = clip.tracks[i].limits.unwrap_or([-1e7, 1e7]);
                    let value = (q[i] + change).clamp(lo, hi);
                    let step = value - q[i];
                    q[i] = value;
                    pos = match joint.kind {
                        Kind::Slider => pos + axis * step,
                        Kind::Hinge => {
                            center
                                + Rotation::from_axis_angle(axis, step.to_radians())
                                    * (pos - center)
                        }
                    };
                }
                pos = forward(&q, &mut parents);
            }
            let residual = pos.distance(goal);
            if !residual.is_finite() || residual > self.tolerance_m {
                return Err(format!(
                    "IK failed at {time} s after {used} iterations, residual {residual} m exceeds {} m",
                    self.tolerance_m
                ));
            }
            for &i in &chain {
                clip.tracks[i].keys.push([time, q[i]])
            }
            results.push(Target {
                time_s: time,
                requested_m: goal,
                achieved_m: pos,
                residual_m: residual,
                iterations: used,
            });
        }
        clip.bind(parts)?;
        Ok((clip, results))
    }
}
