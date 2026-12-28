//! Indexed triangle geometry in metres, right handed, Y up.
pub use glam::{DAffine3 as Transform, DQuat as Rotation, DVec2 as Point2, DVec3 as Point};
pub type Triangle = [u32; 3];
use serde::Serialize;
use std::sync::{Arc, OnceLock};
mod bevel;
mod grid;
pub use grid::height_grid;
mod primitive;
mod repair;
pub use bevel::beveled_box;
pub use repair::{RepairPlan, RepairPolicy};
mod profile;
pub use profile::{arc_tube, bevel, extrude, loft, revolve, sweep};
mod spatial;
pub use spatial::{DistanceIndex, Proximity};
mod predicate;
mod shells;
pub use shells::Shell;
mod topology;
pub use primitive::*;
pub use spatial::{Bvh, DEFAULT_SCAN_BUDGET, IntersectionScan};
pub use topology::{HalfEdges, Report};
pub const MAX_TRIANGLES: usize = 1_000_000;
mod material;
pub use material::noise as value_noise;
pub use material::{Glass, Pattern, Texture};
/// Linear RGB and metallic-roughness data shared by export and rendering.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Surface {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glass: Option<Glass>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture: Option<Texture>,
    pub color: Point,
    pub roughness: f64,
    pub metallic: f64,
    pub emission: f64,
}
pub type Palette = std::collections::BTreeMap<u32, Surface>;
impl Surface {
    pub fn swatch(slot: u32) -> Self {
        let color = match slot {
            0 => Point::new(0.045, 0.29, 0.30),
            1 => Point::new(0.285, 0.110, 0.041),
            2 => Point::new(0.655, 0.352, 0.134),
            _ => Point::splat(0.45),
        };
        Self {
            glass: None,
            texture: None,
            color,
            roughness: 0.51,
            metallic: 0.,
            emission: 0.,
        }
    }
    pub fn valid(&self) -> bool {
        self.color.is_finite()
            && self.color.min_element() >= 0.
            && self.color.max_element() <= 1.
            && (0.0..=1.).contains(&self.roughness)
            && (0.0..=1.).contains(&self.metallic)
            && (0.0..=10000.).contains(&self.emission)
            && self.glass.is_none_or(|g| {
                g.valid()
                    && self.texture.is_none()
                    && self.emission == 0.
                    && self.metallic == 0.
                    && self.roughness == 0.
            })
            && self
                .texture
                .is_none_or(|t| t.valid() && self.emission == 0.)
    }
}
pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug)]
pub struct Mesh {
    positions: Arc<[Point]>,
    triangles: Arc<[Triangle]>,
    labels: Option<Arc<[FaceLabel]>>,
    // Shared only while both geometry buffers stay immutable. Face labels do not
    // affect the geometric checks. Cut indices never own earlier meshes.
    checks: Arc<Checks>,
}

#[derive(Debug, Default)]
struct Checks {
    // Only for a proven closed, oriented single component with no unused
    // vertices. This reference face depends on the indices alone.
    connected_root: OnceLock<u32>,
    topology: OnceLock<(Report, Vec<u32>)>,
    single_shell_volume: OnceLock<f64>,
    intersections: OnceLock<IntersectionScan>,
    cut: OnceLock<Box<spatial::CutIndex>>,
}

/// Source binding, triangle in its original snapshot, and material slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceLabel {
    pub source: Arc<str>,
    pub face: u32,
    pub material: u32,
    pub other_faces: Vec<u32>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Bounds {
    pub min: Point,
    pub max: Point,
}
impl Bounds {
    pub fn of(points: &[Point]) -> Option<Self> {
        let first = *points.first()?;
        Some(points.iter().fold(
            Self {
                min: first,
                max: first,
            },
            |b, &p| Self {
                min: b.min.min(p),
                max: b.max.max(p),
            },
        ))
    }
    pub fn size(self) -> Point {
        self.max - self.min
    }
}

/// Named scene part. Cloning a part shares both immutable mesh buffers.
#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub mesh: Mesh,
}

impl Mesh {
    /// Structural checks only. Use inspection before accepting a mesh as a solid.
    pub fn new(positions: Vec<Point>, triangles: Vec<Triangle>) -> Result<Self> {
        if triangles.len() > MAX_TRIANGLES {
            return Err("mesh budget exceeded".into());
        }
        Self::with_indices(positions, triangles.into())
    }
    fn with_indices(positions: Vec<Point>, triangles: Arc<[Triangle]>) -> Result<Self> {
        if triangles.len() > MAX_TRIANGLES || positions.len() > 3 * MAX_TRIANGLES {
            return Err("mesh budget exceeded".into());
        }
        if let Some(i) = positions
            .iter()
            .position(|p| !p.is_finite() || p.abs().max_element() > 1e50)
        {
            return Err(format!(
                "vertex {i} outside finite coordinate range ±1e50 m"
            ));
        }
        if let Some(i) = triangles
            .iter()
            .position(|t| t.iter().any(|&v| v as usize >= positions.len()))
        {
            return Err(format!("triangle {i} has an out-of-range vertex index"));
        }
        Ok(Self {
            positions: positions.into(),
            triangles,
            labels: None,
            checks: Arc::default(),
        })
    }
    pub fn labels(&self) -> Option<&[FaceLabel]> {
        self.labels.as_deref()
    }
    pub fn with_labels(mut self, labels: Vec<FaceLabel>) -> Result<Self> {
        if labels.len() != self.triangles.len() {
            return Err("one label required per face".into());
        }
        self.labels = Some(labels.into());
        Ok(self)
    }
    pub fn labeled(mut self, source: &str) -> Self {
        if self.labels.is_none() {
            let id: Arc<str> = Arc::from(source);
            self.labels = Some(
                (0..self.triangles.len() as u32)
                    .map(|face| FaceLabel {
                        source: id.clone(),
                        face,
                        material: 0,
                        other_faces: vec![],
                    })
                    .collect(),
            );
        } else if let Some(labels) = &mut self.labels
            && labels.iter().any(|l| l.source.is_empty())
        {
            let id: Arc<str> = Arc::from(source);
            for label in Arc::make_mut(labels) {
                if label.source.is_empty() {
                    label.source = id.clone()
                }
            }
        }
        self
    }
    pub fn with_material(self, material: u32) -> Self {
        let mut m = self.labeled("");
        for label in Arc::make_mut(m.labels.as_mut().unwrap()) {
            label.material = material
        }
        m
    }
    pub fn shares_geometry(&self, other: &Mesh) -> bool {
        Arc::ptr_eq(&self.triangles, &other.triangles)
            && Arc::ptr_eq(&self.positions, &other.positions)
    }
    /// Require equal exact coordinate differences after rounding into the world buffer.
    /// A requested translation alone is insufficient, since a large offset can collapse edges.
    pub fn is_exact_translation_of(&self, original: &Mesh) -> bool {
        if self.shares_geometry(original) {
            return true;
        }
        if !Arc::ptr_eq(&self.triangles, &original.triangles)
            || self.positions.len() != original.positions.len()
            || self.positions.is_empty()
        {
            return false;
        }
        // Error-free Two-Diff, component by component. Mesh coordinates are bounded and finite.
        let difference = |a: Point, b: Point| {
            let hi = a - b;
            let v = a - hi;
            let lo = (a - (hi + v)) + (v - b);
            (hi, lo)
        };
        let first = difference(self.positions[0], original.positions[0]);
        self.positions
            .iter()
            .zip(original.positions.iter())
            .all(|(&a, &b)| difference(a, b) == first)
    }
    /// Replace only the coordinates. Keep indexing and provenance for vertex animation.
    /// As with new(), callers must check the resulting solid separately.
    pub fn with_positions(&self, positions: Vec<Point>) -> Result<Self> {
        if positions.len() != self.positions.len()
            || positions
                .iter()
                .any(|p| !p.is_finite() || p.abs().max_element() > 1e50)
        {
            return Err("deformation needs one finite, in-range position per vertex".into());
        }
        Ok(Self {
            positions: positions.into(),
            triangles: self.triangles.clone(),
            labels: self.labels.clone(),
            // The index buffer and vertex count are unchanged. Never inherit
            // bounds, measurements, validity, spatial indices or scan results.
            checks: Arc::new(Checks {
                connected_root: self.checks.connected_root.clone(),
                ..Checks::default()
            }),
        })
    }
    /// Copy current attribution to an already placed mesh with identical face indexing.
    pub fn with_labels_from(mut self, source: &Mesh) -> Result<Self> {
        if !Arc::ptr_eq(&self.triangles, &source.triangles) {
            return Err("face indexing is not shared".into());
        }
        self.labels = source.labels.clone();
        Ok(self)
    }
    pub fn positions(&self) -> &[Point] {
        &self.positions
    }
    pub fn triangles(&self) -> &[Triangle] {
        &self.triangles
    }
    pub fn bounds(&self) -> Option<Bounds> {
        Bounds::of(&self.positions)
    }
    pub fn transformed(&self, t: Transform) -> Result<Self> {
        let det = t.matrix3.determinant();
        if !det.is_finite() || det == 0. || !t.is_finite() {
            return Err("singular or non-finite transform".into());
        }
        let mut next = self.clone();
        next.checks = Arc::default();
        next.positions = self
            .positions
            .iter()
            .map(|&p| t.transform_point3(p))
            .collect();
        if next
            .positions
            .iter()
            .any(|p| !p.is_finite() || p.abs().max_element() > 1e50)
        {
            return Err("transform exceeds coordinate range".into());
        }
        if det < 0. {
            for tri in Arc::make_mut(&mut next.triangles) {
                tri.swap(1, 2)
            }
        }
        Ok(next)
    }
    /// Concatenate indexed shells without welding or removing intersections.
    pub fn compose<'a>(meshes: impl IntoIterator<Item = &'a Mesh>) -> Result<Self> {
        let (mut vertices, mut faces) = (Vec::new(), Vec::new());
        let mut labels = vec![];
        let mut tagged = false;
        for mesh in meshes {
            if faces.len() + mesh.triangles.len() > MAX_TRIANGLES
                || vertices.len() + mesh.positions.len() > 3 * MAX_TRIANGLES
            {
                return Err("composition exceeds mesh budget".into());
            }
            let offset = vertices.len() as u32;
            vertices.extend_from_slice(&mesh.positions);
            faces.extend(mesh.triangles.iter().map(|t| t.map(|i| i + offset)));
            tagged |= mesh.labels.is_some();
            labels.push(mesh);
        }
        let m = Self::new(vertices, faces)?;
        if !tagged {
            return Ok(m);
        }
        let mut out = Vec::with_capacity(m.triangles.len());
        for (id, part) in labels.into_iter().enumerate() {
            out.extend_from_slice(
                part.clone()
                    .labeled(&format!("part_{id}"))
                    .labels()
                    .unwrap(),
            )
        }
        m.with_labels(out)
    }
}
