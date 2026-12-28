//! Bind articulated tracks to an immutable solved scene. Units are metres, degrees and seconds.
use axiom_geometry::{Part, Point as V, Result, Rotation, Transform};
use serde::Deserialize;
mod audit;
mod framing;
pub use framing::Framing;
mod linkage;
mod loads;
pub use linkage::Linkage;
pub use loads::{LoadPlan, LoadReport};
mod ik;
mod skin;
pub use ik::{Reach, Target};
pub mod breakaway;
pub mod calibration;
pub mod drive;
mod dynamics;
pub mod fitplan;
mod flight;
pub mod manufacturing;
pub mod mechanics;
pub mod preload;
pub mod removal;
pub mod resonator;
pub mod retention;
pub mod rotor;
pub mod spindle;
mod sweep;
pub use audit::{Group, PairReport, Plan, Report, Verdict};
pub use dynamics::{Body, BodyReport, Impact, Simulation};
pub use flight::{Collision, Flight, FlightReport, Sphere};
pub use skin::{Binding, Skin};
use std::collections::BTreeMap;
pub use sweep::Sweep;

#[derive(Clone, Debug, serde::Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    pub name: String,
    pub tracks: Vec<Track>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linkages: Vec<Linkage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skins: Vec<Skin>,
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Hinge,
    Slider,
}

#[derive(Clone, Debug, serde::Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Track {
    pub name: String,
    pub parent: Option<String>,
    pub pivot_part: String,
    pub members: Vec<String>,
    pub axis: [f64; 3],
    #[serde(default)]
    pub kind: Kind,
    /// Inclusive mechanical limits in degrees for a hinge, metres for a slider.
    pub limits: Option<[f64; 2]>,
    /// [seconds, unwrapped degrees or travel in metres].
    #[serde(default)]
    pub keys: Vec<[f64; 2]>,
}
pub struct Timeline<'a> {
    pub name: String,
    parts: &'a [Part],
    joints: Vec<Joint>,
    loops: Vec<linkage::Bound>,
    owner: Vec<Option<usize>>,
    duration: f64,
    skins: BTreeMap<String, Binding>,
}
pub struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    pub members: Vec<String>,
    pub origin: V,
    pub kind: Kind,
    axis: V,
    keys: Vec<[f64; 2]>,
    rate: f64,
    extent: f64,
}
impl Joint {
    /// Sample the exported scalar channel. For constrained native playback
    /// use Timeline::joint_values, which solves the loops at the requested time.
    pub fn at(&self, time: f64) -> f64 {
        let i = self.keys.partition_point(|k| k[0] <= time);
        if i == 0 {
            return self.keys[0][1];
        }
        let [a, x] = self.keys[i - 1];
        if i == self.keys.len() {
            return x;
        }
        let [b, y] = self.keys[i];
        x + (y - x) * ((time - a) / (b - a))
    }
    fn local_value(&self, q: f64) -> Transform {
        match self.kind {
            Kind::Slider => Transform::from_translation(self.axis * q),
            Kind::Hinge => {
                let r = Rotation::from_axis_angle(self.axis, q.to_radians());
                Transform::from_rotation_translation(r, self.origin - r * self.origin)
            }
        }
    }
    /// Samples for linear glTF translation or short-arc quaternion interpolation.
    pub fn channel(&self) -> (Vec<f32>, Vec<f32>) {
        let mut times = vec![];
        let mut values = vec![];
        for &[t, v] in &self.keys {
            times.push(t as f32);
            match self.kind {
                Kind::Hinge => values.extend(
                    Rotation::from_axis_angle(self.axis, v.to_radians())
                        .as_quat()
                        .normalize()
                        .to_array(),
                ),
                Kind::Slider => values.extend((self.axis * v).as_vec3().to_array()),
            }
        }
        (times, values)
    }
}
fn identifier(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
impl Clip {
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() > 65536 {
            return Err("motion file exceeds 64 KiB".into());
        }
        serde_json::from_str(text).map_err(|e| format!("invalid motion JSON: {e}"))
    }
    pub fn bind<'a>(&self, parts: &'a [Part]) -> Result<Timeline<'a>> {
        if !identifier(&self.name) || !(1..=128).contains(&self.tracks.len()) {
            return Err("expected a motion name and 1..128 tracks".into());
        }
        let known: BTreeMap<_, _> = parts
            .iter()
            .enumerate()
            .map(|(i, p)| (p.name.as_str(), i))
            .collect();
        if known.len() != parts.len() {
            return Err("duplicate part names in solved scene".into());
        }
        let mut owner = vec![None; parts.len()];
        let mut indices = BTreeMap::new();
        let mut joints = vec![];
        let mut duration = 0f64;
        let mut budget = 16384;
        if self.linkages.len() > 63 {
            return Err("motion supports at most 63 linkage loops".into());
        }
        for t in &self.tracks {
            let parent = t
                .parent
                .as_deref()
                .map(|s| {
                    indices
                        .get(s)
                        .copied()
                        .ok_or_else(|| format!("parent '{s}' must precede child"))
                })
                .transpose()?;
            if !identifier(&t.name)
                || known.contains_key(t.name.as_str())
                || indices.insert(t.name.as_str(), joints.len()).is_some()
            {
                return Err(format!("invalid or duplicate joint '{}'", t.name));
            }
            let anchor = known
                .get(t.pivot_part.as_str())
                .ok_or_else(|| format!("missing pivot part '{}'", t.pivot_part))?;
            let bounds = parts[*anchor].mesh.bounds().ok_or("empty pivot part")?;
            let origin = (bounds.min + bounds.max) * 0.5;
            if !origin.is_finite() {
                return Err("each track needs a finite pivot".into());
            }
            for s in &t.members {
                let Some(&i) = known.get(s.as_str()) else {
                    return Err(format!("missing moving part '{s}'"));
                };
                if owner[i].replace(joints.len()).is_some() || parts[i].mesh.triangles().is_empty()
                {
                    return Err(format!("empty or repeated moving part '{s}'"));
                }
            }
            let axis = V::from(t.axis)
                .try_normalize()
                .ok_or("invalid rotation or slide axis")?;
            if self
                .linkages
                .iter()
                .any(|l| l.coupler == t.name || l.output == t.name)
            {
                if !t.keys.is_empty() || t.limits.is_some() {
                    return Err(format!(
                        "solved joint '{}' cannot have keys or limits",
                        t.name
                    ));
                }
                joints.push(Joint {
                    name: t.name.clone(),
                    parent,
                    members: t.members.clone(),
                    origin,
                    axis,
                    kind: t.kind,
                    keys: vec![],
                    rate: 0.,
                    extent: 0.,
                });
                continue;
            }
            if t.keys.len() < 2
                || t.keys[0][0] != 0.
                || t.keys
                    .iter()
                    .flatten()
                    .any(|x| !x.is_finite() || x.abs() > 1e7)
            {
                return Err("expected two or more finite [time,value] keys starting at zero, magnitude <= 1e7".into());
            }
            if let Some([lo, hi]) = t.limits
                && (!lo.is_finite()
                    || !hi.is_finite()
                    || lo > hi
                    || t.keys.iter().any(|k| k[1] < lo || k[1] > hi))
            {
                return Err(format!("invalid or exceeded travel limits on '{}'", t.name));
            }
            let mut keys = vec![t.keys[0]];
            let mut rate = 0f64;
            // Split full turns before converting to quaternions. Both playback and export use these knots.
            for pair in t.keys.windows(2) {
                let [a, x] = pair[0];
                let [b, y] = pair[1];
                let steps = if t.kind == Kind::Hinge {
                    // Some DCC importers normalize linear quaternion components.
                    // Shorter arcs bound the observed drift of weighted vertices.
                    let arc = if self.linkages.iter().any(|l| l.input == t.name) {
                        0.5
                    } else if self.skins.is_empty() {
                        90.
                    } else {
                        4.
                    };
                    ((y - x).abs() / arc).ceil().max(1.) as usize
                } else {
                    1
                };
                if steps >= budget {
                    return Err("motion exceeds 16384 expanded keys".into());
                }
                budget -= steps;
                for n in 1..=steps {
                    let u = n as f64 / steps as f64;
                    let point = if n == steps {
                        [b, y]
                    } else {
                        [a + (b - a) * u, x + (y - x) * u]
                    };
                    let [last, v] = *keys.last().unwrap();
                    if point[0] as f32 <= last as f32 {
                        return Err(
                            "motion times must increase at f32 precision, including subdivisions"
                                .into(),
                        );
                    }
                    rate = rate.max((point[1] - v).abs() / (point[0] - last));
                    keys.push(point);
                }
            }
            budget -= 1;
            let extent = t.keys.iter().map(|k| k[1].abs()).fold(0., f64::max);
            duration = duration.max(keys.last().unwrap()[0]);
            joints.push(Joint {
                name: t.name.clone(),
                parent,
                members: t.members.clone(),
                origin,
                axis,
                kind: t.kind,
                keys,
                rate,
                extent,
            });
        }
        let skins = self.bind_skins(&known, &joints, &owner)?;
        for (i, j) in joints.iter().enumerate() {
            if j.members.is_empty()
                && !joints.iter().any(|k| k.parent == Some(i))
                && !skins.values().any(|s| s.joints().contains(&i))
            {
                return Err(format!("unused terminal joint '{}'", j.name));
            }
        }
        let mut timeline = Timeline {
            loops: vec![],
            skins,
            name: self.name.clone(),
            parts,
            joints,
            owner,
            duration,
        };
        timeline.bind_linkages(self, &indices, &known, budget)?;
        Ok(timeline)
    }
}
impl<'a> Timeline<'a> {
    pub fn duration(&self) -> f64 {
        self.duration
    }
    pub fn joints(&self) -> &[Joint] {
        &self.joints
    }
    pub fn parts(&self) -> &'a [Part] {
        self.parts
    }
    fn frames(&self, t: f64) -> Result<Vec<Transform>> {
        let mut frames: Vec<Transform> = vec![];
        let values = self.joint_values(t)?;
        for (j, value) in self.joints.iter().zip(values) {
            let local = j.local_value(value);
            frames.push(if let Some(parent) = j.parent {
                frames[parent] * local
            } else {
                local
            });
        }
        Ok(frames)
    }
    pub fn transforms(&self, t: f64) -> Result<Vec<Transform>> {
        if self.has_skins() {
            return Err("skinning requires a vertex pose instead of rigid transforms".into());
        }
        if !(0.0..=self.duration).contains(&t) {
            return Err(format!("time must lie in [0, {}] seconds", self.duration));
        }
        let frames = self.frames(t)?;
        Ok(self
            .owner
            .iter()
            .map(|&owner| owner.map_or(Transform::IDENTITY, |i| frames[i]))
            .collect())
    }
    pub fn pose(&self, t: f64) -> Result<Vec<Part>> {
        if !(0.0..=self.duration).contains(&t) {
            return Err(format!("time must lie in [0, {}] seconds", self.duration));
        }
        let frames = self.frames(t)?;
        self.parts
            .iter()
            .zip(&self.owner)
            .map(|(p, &owner)| {
                if let Some(s) = self.skin(&p.name) {
                    return Ok(Part {
                        name: p.name.clone(),
                        mesh: s.deform(&p.mesh, &frames)?,
                    });
                }
                let x = owner.map_or(Transform::IDENTITY, |i| frames[i]);
                if x == Transform::IDENTITY {
                    return Ok(p.clone());
                }
                Ok(Part {
                    name: p.name.clone(),
                    mesh: p.mesh.transformed(x)?,
                })
            })
            .collect()
    }
    // Enclose each moving part with a ball, then propagate it toward the root.
    // The sum of ancestor speed bounds includes the full travel of child joints.
    fn speed_bound(&self, i: usize) -> f64 {
        self.chain_speed(i, self.owner[i])
    }
    fn chain_speed(&self, i: usize, mut at: Option<usize>) -> f64 {
        let mut center = None;
        let mut radius = 0.;
        let mut speed = 0.;
        while let Some(index) = at {
            let j = &self.joints[index];
            match j.kind {
                Kind::Slider => {
                    speed += j.rate;
                    radius += j.extent;
                }
                Kind::Hinge => {
                    radius += match center {
                        Some(c) => j.origin.distance(c),
                        None => self.parts[i]
                            .mesh
                            .positions()
                            .iter()
                            .map(|p| p.distance(j.origin))
                            .fold(0., f64::max),
                    };
                    center = Some(j.origin);
                    speed += j.rate.to_radians() * radius;
                }
            }
            at = j.parent;
        }
        speed
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (Clip, Vec<Part>) {
        let text = r#"{"name":"spin","tracks":[{"name":"axle","axis":[0,0,1],"pivot_part":"fan","members":["fan"],"keys":[[0,0],[2,-720]]}]}"#;
        let parts = vec![Part {
            name: "fan".into(),
            mesh: axiom_geometry::cuboid(V::ONE).unwrap(),
        }];
        (Clip::parse(text).unwrap(), parts)
    }
    #[test]
    fn preserves_signed_revolutions() {
        let (clip, p) = fixture();
        let bound = clip.bind(&p).unwrap();
        let j = &bound.joints[0];
        let (times, rotations) = j.channel();
        assert_eq!(times.len(), 9);
        assert_eq!(times[1], 0.25);
        for (i, q) in rotations.as_chunks::<4>().0.iter().enumerate() {
            let r = glam::Quat::from_array(*q) * glam::Vec3::X;
            let expected = [
                glam::Vec3::X,
                glam::Vec3::NEG_Y,
                glam::Vec3::NEG_X,
                glam::Vec3::Y,
            ][i % 4];
            assert!(r.distance(expected) < 1e-5);
        }
    }
    #[test]
    fn rejects_ambiguous_and_unbounded_tracks() {
        let (clip, p) = fixture();
        for change in 0..7 {
            let mut c = clip.clone();
            let t = &mut c.tracks[0];
            match change {
                0 => t.parent = Some(t.name.clone()),
                1 => t.members.push("fan".into()),
                2 => t.axis = [0.; 3],
                3 => t.keys[1][0] = 0.,
                4 => t.keys[1][1] = 1e7,
                5 => t.pivot_part = "ghost".into(),
                _ => t.keys = vec![[0., 0.], [10., 0.], [10.000000001, 1.]],
            }
            assert!(c.bind(&p).is_err());
        }
    }
}
