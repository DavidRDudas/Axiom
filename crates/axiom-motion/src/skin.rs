//! Piecewise linear weights in solved rest coordinates. Reevaluate on every LOD.
use super::*;
use axiom_geometry::Mesh;

#[derive(Clone, Debug, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Skin {
    pub part: String,
    pub axis: [f64; 3],
    /// Signed coordinate in metres along the normalized axis and a joint name.
    pub stops: Vec<(f64, String)>,
}
pub struct Binding {
    axis: V,
    stops: Vec<f64>,
    joints: Vec<usize>,
}
impl Binding {
    pub fn joints(&self) -> &[usize] {
        &self.joints
    }
    /// Indices into this skin's palette, and the weight of the second influence.
    pub fn weights(&self, point: V) -> ([usize; 2], f64) {
        let s = self.axis.dot(point);
        let i = self
            .stops
            .partition_point(|&t| t < s)
            .clamp(1, self.stops.len() - 1);
        let t = ((s - self.stops[i - 1]) / (self.stops[i] - self.stops[i - 1])).clamp(0., 1.);
        ([i - 1, i], t)
    }
    pub(super) fn point(&self, p: V, frames: &[Transform]) -> V {
        let ([a, b], t) = self.weights(p);
        let map = |i: usize| frames[self.joints[i]].transform_point3(p);
        map(a).lerp(map(b), t)
    }
    pub(super) fn deform(&self, mesh: &Mesh, frames: &[Transform]) -> Result<Mesh> {
        let vertices = mesh
            .positions()
            .iter()
            .map(|&p| self.point(p, frames))
            .collect();
        mesh.with_positions(vertices)
    }
}

impl Clip {
    pub(super) fn bind_skins(
        &self,
        parts: &BTreeMap<&str, usize>,
        joints: &[Joint],
        owners: &[Option<usize>],
    ) -> Result<BTreeMap<String, Binding>> {
        let mut result = BTreeMap::new();
        let root = |mut i: usize| {
            while let Some(j) = joints[i].parent {
                i = j
            }
            i
        };
        for s in &self.skins {
            let &id = parts
                .get(s.part.as_str())
                .ok_or_else(|| format!("unknown skin part '{}'", s.part))?;
            if owners[id].is_some() || result.contains_key(&s.part) {
                return Err(format!("conflicting ownership for skin '{}'", s.part));
            }
            let axis = V::from(s.axis).try_normalize().ok_or("invalid skin axis")?;
            if !(2..=128).contains(&s.stops.len())
                || s.stops.iter().any(|(v, _)| !v.is_finite() || v.abs() > 1e7)
                || s.stops.windows(2).any(|p| p[1].0 - p[0].0 < 1e-10)
            {
                return Err(
                    "skin needs 2..128 increasing finite stops separated by at least 1e-10 m"
                        .into(),
                );
            }
            let mut ids = vec![];
            for (_, name) in &s.stops {
                let i = joints
                    .iter()
                    .position(|j| j.name == *name)
                    .ok_or_else(|| format!("unknown bone '{name}'"))?;
                if ids.contains(&i) || ids.first().is_some_and(|&k| root(k) != root(i)) {
                    return Err("skin bones must be unique in a single hierarchy".into());
                }
                ids.push(i);
            }
            result.insert(
                s.part.clone(),
                Binding {
                    axis,
                    stops: s.stops.iter().map(|s| s.0).collect(),
                    joints: ids,
                },
            );
        }
        Ok(result)
    }
}
impl Timeline<'_> {
    pub fn skin(&self, name: &str) -> Option<&Binding> {
        self.skins.get(name)
    }
    pub fn has_skins(&self) -> bool {
        !self.skins.is_empty()
    }
}
