//! Experimental inverse modeling of primitives and simple CSG solids from unlabeled samples.
//! This crate never reads the source program or invokes a mesh constructor.
use glam::{DMat3, DVec3 as V};
use serde::{Deserialize, Serialize};
use std::fmt::Write;
mod cuts;
mod feature;
mod holdout;
mod housing;
mod orientation;
mod recess;
mod registration;
mod scan;
mod segment;
mod support;
pub use cuts::{CenterSupport, CutEvidence, Patch};
pub use feature::Feature;
pub use holdout::{DepthCheck, ViewCheck};
pub use housing::{
    ContourFit, CutProfile, Housing, InnerWall, ObliqueFit, Section, SideCut, SideFit, WallStep,
};
pub use recess::{Bore, Opening, Plate};
pub use recess::{Confidence, PlaneEstimate, Recess, RecessSet, SplitCheck};
pub use registration::Registration;
pub use scan::{Scan, ScanReport};
pub use segment::{LabelMap, Segmentation, SurfacePatch};
pub use support::Coverage;
const SUPPORT_BUDGET: usize = 32_000_000;

#[derive(Debug, Serialize)]
pub struct Rejection {
    pub message: String,
    pub component: Option<usize>,
    pub best_forward_max_m: Option<f64>,
    pub unsupported: Option<Coverage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insufficient_cut_evidence: Option<Box<CutEvidence>>,
}
impl From<String> for Rejection {
    fn from(message: String) -> Self {
        Self {
            message,
            component: None,
            best_forward_max_m: None,
            unsupported: None,
            insufficient_cut_evidence: None,
        }
    }
}
impl From<&str> for Rejection {
    fn from(s: &str) -> Self {
        s.to_owned().into()
    }
}
type Result<T> = std::result::Result<T, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cloud {
    pub points: Vec<V>,
    pub link_m: f64,
    pub tolerance_m: f64,
    pub penalty_m2: f64,
}
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Box,
    Sphere,
    Cylinder,
}
#[derive(Clone, Copy, Debug)]
struct Model {
    kind: Kind,
    center: V,
    // XYZ lengths, radius only, or radius and height.
    size: V,
    frame: DMat3,
    feature: Option<Feature>,
}
#[derive(Serialize)]
pub struct Fit {
    pub kind: Kind,
    pub dimensions_m: Vec<f64>,
    pub origin_m: V,
    pub pitch_m: Option<V>,
    pub count: usize,
    pub parameters: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation_deg: Option<V>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feature: Option<Feature>,
    pub coverage: Vec<Coverage>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cut_evidence: Vec<CutEvidence>,
    pub max_error_m: f64,
    pub sum_component_mse_m2: f64,
}
#[derive(Serialize)]
pub struct Inference {
    #[serde(skip)]
    pub source: String,
    /// Original points ordered by corresponding emitted piece.
    #[serde(skip)]
    pub samples: Vec<Vec<V>>,
    pub fits: Vec<Fit>,
    pub independent_parameters: usize,
    pub selected_parameters: usize,
    pub independent_score_m2: f64,
    pub selected_score_m2: f64,
    pub candidates: usize,
    pub components: usize,
    pub support_comparisons: usize,
    pub rejected_by_coverage: usize,
    pub point_count: usize,
    pub link_m: f64,
    pub tolerance_m: f64,
    pub penalty_m2: f64,
}
fn order(a: &V, b: &V) -> std::cmp::Ordering {
    a.x.total_cmp(&b.x)
        .then(a.y.total_cmp(&b.y))
        .then(a.z.total_cmp(&b.z))
}
fn box_distance(d: V) -> f64 {
    (d.max(V::ZERO).length() + d.max_element().min(0.)).abs()
}
impl Model {
    fn extra_parameters(self) -> usize {
        let rotations = if self.frame == DMat3::IDENTITY {
            0
        } else if self.kind == Kind::Cylinder {
            2
        } else {
            3
        };
        rotations + self.feature.map_or(0, Feature::parameters)
    }
    fn dimensions(self) -> usize {
        match self.kind {
            Kind::Box => 3,
            Kind::Sphere => 1,
            Kind::Cylinder => 2,
        }
    }
    fn error(self, pts: &[V]) -> (f64, f64) {
        let mut sum = 0.;
        let mut peak = 0f64;
        for &p in pts {
            let v = self.frame.transpose() * (p - self.center);
            let d = match self.kind {
                Kind::Box => v.abs() - self.size * 0.5,
                Kind::Sphere => V::new(v.length() - self.size.x, -1e20, -1e20),
                Kind::Cylinder => V::new(
                    v.x.hypot(v.z) - self.size.x,
                    v.y.abs() - self.size.y * 0.5,
                    -1e20,
                ),
            };
            let e = self.feature.map_or_else(
                || box_distance(d),
                |f| feature::distance(v, self.size * 0.5, f),
            );
            sum += e * e;
            peak = peak.max(e);
        }
        (sum / pts.len() as f64, peak)
    }
}
// Center the algebraic least-squares system to avoid squaring world coordinates.
fn candidates(points: &[V]) -> Result<[Model; 3]> {
    let (mut min, mut max) = (V::INFINITY, V::NEG_INFINITY);
    let mean = points.iter().sum::<V>() / points.len() as f64;
    let mut matrix = DMat3::ZERO;
    let mut rhs = V::ZERO;
    for &p in points {
        min = min.min(p);
        max = max.max(p);
        let q = p - mean;
        matrix += DMat3::from_cols(q * q.x, q * q.y, q * q.z);
        rhs += q * q.length_squared();
    }
    let size = max - min;
    let center = (min + max) * 0.5;
    if points.len() < 8
        || size.min_element() < 1e-6
        || matrix.determinant() <= 1e-14 * matrix.x_axis.x * matrix.y_axis.y * matrix.z_axis.z
    {
        return Err("need at least eight noncoplanar samples spanning each solid".into());
    }
    let origin = mean + matrix.inverse() * rhs * 0.5;
    let radius = points.iter().map(|p| p.distance(origin)).sum::<f64>() / points.len() as f64;
    let r = points
        .iter()
        .map(|p| (p.x - center.x).hypot(p.z - center.z))
        .fold(0., f64::max);
    Ok([
        Model {
            frame: DMat3::IDENTITY,
            feature: None,
            kind: Kind::Box,
            center,
            size,
        },
        Model {
            frame: DMat3::IDENTITY,
            feature: None,
            kind: Kind::Sphere,
            center: origin,
            size: V::X * radius,
        },
        Model {
            frame: DMat3::IDENTITY,
            feature: None,
            kind: Kind::Cylinder,
            center,
            size: V::new(r, size.y, 0.),
        },
    ])
}

struct Piece {
    points: Vec<V>,
    model: Model,
    score: f64,
}
impl Fit {
    fn score(&self, penalty: f64) -> f64 {
        self.sum_component_mse_m2
            + self.coverage.iter().map(|x| x.excess_mse_m2).sum::<f64>()
            + penalty * self.parameters as f64
    }
}
fn fit_group(
    group: &[Piece],
    cloud: &Cloud,
    budget: &mut usize,
    scan: Option<&Scan>,
) -> Result<Fit> {
    let n = group.len() as f64;
    let mid = (n - 1.) * 0.5;
    let mut m = group[0].model;
    if group.len() > 1 && m.frame != DMat3::IDENTITY {
        m.frame = orientation::average(group)
    }
    m.feature = Feature::average(group);
    m.size = group.iter().map(|p| p.model.size).sum::<V>() / n;
    m.center = group.iter().map(|p| p.model.center).sum::<V>() / n;
    let pitch = (n >= 3.).then(|| {
        let dx = group
            .iter()
            .enumerate()
            .map(|(i, p)| (i as f64 - mid) * (p.model.center - m.center))
            .sum::<V>();
        dx / (n * (n * n - 1.) / 12.)
    });
    let step = pitch.unwrap_or_default();
    let origin = m.center - mid * step;
    let (mut sum, mut peak) = (0., 0f64);
    let mut coverage = vec![];
    let mut cut_evidence = vec![];
    for (i, p) in group.iter().enumerate() {
        m.center = origin + i as f64 * step;
        let (err, max) = m.error(&p.points);
        cut_evidence.extend(m.cut_evidence(&p.points, cloud, scan));
        coverage.push(m.coverage(&p.points, cloud.link_m, cloud.tolerance_m, budget)?);
        sum += err;
        peak = peak.max(max);
    }
    Ok(Fit {
        coverage,
        cut_evidence,
        rotation_deg: (m.frame != DMat3::IDENTITY).then(|| orientation::angles(m.frame)),
        feature: m.feature,
        kind: m.kind,
        dimensions_m: m.size.to_array()[..m.dimensions()].to_vec(),
        origin_m: origin,
        pitch_m: pitch,
        count: group.len(),
        parameters: m.dimensions() + m.extra_parameters() + if pitch.is_some() { 6 } else { 3 },
        max_error_m: peak,
        sum_component_mse_m2: sum,
    })
}
fn metres(x: f64) -> String {
    let raw = format!("{x:.15}");
    let value = raw.trim_end_matches('0').trim_end_matches('.');
    format!("{}m", if value == "-0" { "0" } else { value })
}
impl Inference {
    fn emit(&mut self, group: &[Piece], fit: Fit) {
        let i = self.fits.len();
        let s = &mut self.source;
        let mut args = vec![];
        for (j, x) in fit.dimensions_m.iter().enumerate() {
            let keys = match fit.kind {
                Kind::Box => ["width", "height", "depth"],
                Kind::Sphere | Kind::Cylinder => ["radius", "height", ""],
            };
            let name = format!("{}{}", keys[j], i);
            writeln!(s, "param {name} = {}", metres(*x)).unwrap();
            args.push(name);
        }
        let op = match fit.kind {
            Kind::Box => "box",
            Kind::Sphere => "sphere",
            Kind::Cylinder => "cylinder",
        };
        let mut body = if let Some(f) = fit.feature {
            f.emit(i, s)
        } else {
            format!("{op}({})", args.join(", "))
        };
        if let Some(angles) = fit.rotation_deg {
            let mut vars = Vec::new();
            for (k, axis) in ["x", "y", "z"].iter().enumerate() {
                if k == 1 && fit.kind == Kind::Cylinder {
                    vars.push("0deg".into());
                    continue;
                }
                let name = format!("turn{i}_{axis}");
                writeln!(s, "param {name} = {:.15}deg", angles[k]).unwrap();
                vars.push(name);
            }
            write!(body, " | rotate({})", vars.join(", ")).unwrap();
        }
        writeln!(s, "shape{i} = {body}").unwrap();
        let mut xyz = vec![];
        for (k, axis) in ["x", "y", "z"].iter().enumerate() {
            let base = format!("origin{i}_{axis}");
            writeln!(s, "param {base} = {}", metres(fit.origin_m[k])).unwrap();
            if let Some(step) = fit.pitch_m {
                writeln!(s, "param pitch{i}_{axis} = {}", metres(step[k])).unwrap();
                xyz.push(format!("{base} + INDEX * pitch{i}_{axis}"));
            } else {
                xyz.push(base)
            }
        }
        for (j, p) in group.iter().enumerate() {
            let id = self.samples.len();
            let coords = xyz.join(", ").replace("INDEX", &j.to_string());
            writeln!(s, "piece{id} = instance(shape{i}) | translate({coords})").unwrap();
            self.samples.push(p.points.clone());
        }
        self.selected_parameters += fit.parameters;
        self.selected_score_m2 += fit.score(self.penalty_m2);
        self.fits.push(fit);
    }
}

fn oriented_bounds(points: &[V], frame: DMat3, kind: Kind) -> Model {
    let (mut lo, mut hi) = (V::INFINITY, V::NEG_INFINITY);
    for p in points {
        let v = frame.transpose() * *p;
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let mid = (lo + hi) * 0.5;
    let mut size = hi - lo;
    if kind == Kind::Cylinder {
        let radius = points
            .iter()
            .map(|p| {
                let v = frame.transpose() * *p - mid;
                v.x.hypot(v.z)
            })
            .fold(0., f64::max);
        size = V::new(radius, size.y, 0.);
    }
    Model {
        kind,
        center: frame * mid,
        frame,
        size,
        feature: None,
    }
}
impl Cloud {
    fn select(
        &self,
        points: &[V],
        out: &mut Inference,
        budget: &mut usize,
        scan: Option<&Scan>,
    ) -> std::result::Result<(Model, f64), Rejection> {
        let component = out.components;
        let mut best_forward = f64::INFINITY;
        let mut unsupported: Option<Coverage> = None;
        let mut insufficient_cut_evidence = None;
        let mut select = |models: Vec<Model>| -> Result<Option<(Model, f64)>> {
            let mut best = None;
            let mut consider = |model: Model, best: &mut Option<(Model, f64)>| -> Result<()> {
                out.candidates += 1;
                let (err, peak) = model.error(points);
                best_forward = best_forward.min(peak);
                if peak > self.tolerance_m || !err.is_finite() {
                    return Ok(());
                }
                if let Some(e) = model.cut_evidence(points, self, scan)
                    && !e.supported()
                {
                    insufficient_cut_evidence.get_or_insert_with(|| Box::new(e));
                    return Ok(());
                }
                let c = model.coverage(points, self.link_m, self.tolerance_m, budget)?;
                if c.max_gap_m > c.limit_m {
                    out.rejected_by_coverage += 1;
                    if unsupported.is_none_or(|x| c.max_gap_m - c.limit_m < x.max_gap_m - x.limit_m)
                    {
                        unsupported = Some(c)
                    }
                    return Ok(());
                }
                let score = err
                    + c.excess_mse_m2
                    + self.penalty_m2 * (model.dimensions() + 3 + model.extra_parameters()) as f64;
                if score.is_finite() && best.is_none_or(|(_, s)| score < s) {
                    *best = Some((model, score))
                }
                Ok(())
            };
            for model in models {
                consider(model, &mut best)?;
            }
            if scan.is_some()
                && let Some((m, _)) = best
                && let Some(refined) = scan::refine(m, points, self.tolerance_m)
            {
                consider(refined, &mut best)?;
            }
            Ok(best)
        };
        // Retain the original fit if a simple construction has enough measured support.
        if let Some(m) = select(candidates(points)?.to_vec())? {
            return Ok(m);
        }
        let directions = orientation::hypotheses(points, self.tolerance_m);
        let boxes: Vec<_> = directions
            .boxes
            .iter()
            .map(|&r| oriented_bounds(points, r, Kind::Box))
            .collect();
        let mut tilted: Vec<_> = boxes.iter().skip(1).copied().collect();
        for &v in directions.cylinders.iter().skip(1) {
            tilted.push(oriented_bounds(
                points,
                orientation::cylinder_frame(v),
                Kind::Cylinder,
            ));
        }
        if let Some(m) = select(tilted)? {
            return Ok(m);
        }
        let complex = boxes
            .into_iter()
            .flat_map(|base| feature::propose(points, base, self.tolerance_m, scan.is_some()))
            .collect();
        if let Some(m) = select(complex)? {
            return Ok(m);
        }
        let message = if let Some(radius) = insufficient_cut_evidence
            .as_ref()
            .and_then(|e| e.centers.as_ref())
            .and_then(|c| c.possible_pilot_radius_m)
        {
            format!(
                "component {component} has aligned gaps of radius {radius} m on the floor and back without a supported inner wall"
            )
        } else if insufficient_cut_evidence.is_some() {
            format!("component {component} lacks support for a cut rim, wall, floor or back face")
        } else if let Some(c) = unsupported {
            format!(
                "component {component} lacks surface coverage, sampled gap {} m exceeds {} m",
                c.max_gap_m, c.limit_m
            )
        } else {
            format!(
                "component {component} has no supported construction within {} m",
                self.tolerance_m
            )
        };
        Err(Rejection {
            message,
            component: Some(component),
            best_forward_max_m: Some(best_forward),
            unsupported,
            insufficient_cut_evidence,
        })
    }
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() > 1 << 20 {
            return Err("cloud exceeds 1 MiB".into());
        }
        serde_json::from_str(text).map_err(|e| format!("invalid cloud JSON: {e}"))
    }
    pub fn infer(&self) -> Result<Inference> {
        self.infer_detailed().map_err(|r| r.message)
    }
    pub fn infer_detailed(&self) -> std::result::Result<Inference, Rejection> {
        self.fit(None)
    }
    fn validate_samples(&self, limit: usize) -> Result<()> {
        if !(8..=limit).contains(&self.points.len())
            || self
                .points
                .iter()
                .any(|v| !v.is_finite() || v.abs().max_element() > 1e4)
            || !(1e-8..=1e4).contains(&self.link_m)
            || !(1e-10..=1e3).contains(&self.tolerance_m)
            || !(0.0..=1e6).contains(&self.penalty_m2)
        {
            return Err(format!(
                "expected 8..{limit} bounded points in metres, positive link and tolerance and nonnegative complexity penalty"
            ));
        }
        Ok(())
    }

    fn fit(&self, scan: Option<&Scan>) -> std::result::Result<Inference, Rejection> {
        self.validate_samples(4096)?;
        let mut budget = SUPPORT_BUDGET;
        let mut pts = self.points.clone();
        pts.sort_by(order);
        let mut seen = vec![false; pts.len()];
        let mut groups: Vec<Vec<Piece>> = vec![];
        let mut out = Inference {
            source:
                "# Experimental surface fit, metres. Inspect unsupported geometry before use.\n"
                    .into(),
            samples: vec![],
            fits: vec![],
            independent_parameters: 0,
            selected_parameters: 0,
            independent_score_m2: 0.,
            selected_score_m2: 0.,
            candidates: 0,
            components: 0,
            support_comparisons: 0,
            rejected_by_coverage: 0,
            point_count: pts.len(),
            link_m: self.link_m,
            tolerance_m: self.tolerance_m,
            penalty_m2: self.penalty_m2,
        };
        for i in 0..pts.len() {
            if seen[i] {
                continue;
            }
            if out.components >= 64 {
                return Err("maximum 64 connected components".into());
            }
            let mut points = vec![];
            let mut stack = vec![i];
            seen[i] = true;
            while let Some(k) = stack.pop() {
                points.push(pts[k]);
                for (j, &p) in pts.iter().enumerate() {
                    if !seen[j] && pts[k].distance_squared(p) <= self.link_m * self.link_m {
                        stack.push(j);
                        seen[j] = true;
                    }
                }
            }
            out.components += 1;
            let (m, score) =
                self.select(&points, &mut out, &mut budget, scan)
                    .map_err(|mut e| {
                        e.component = Some(out.components);
                        e
                    })?;
            out.independent_parameters += 3 + m.dimensions() + m.extra_parameters();
            out.independent_score_m2 += score;
            let piece = Piece {
                points,
                model: m,
                score,
            };
            let similar = groups.iter_mut().find(|g| {
                let same_feature = match (m.feature, g[0].model.feature) {
                    (None, None) => true,
                    (Some(f), Some(g)) => f.similar(g, 4. * self.tolerance_m),
                    _ => false,
                };
                same_feature
                    && g[0].model.kind == m.kind
                    && (m.frame == DMat3::IDENTITY) == (g[0].model.frame == DMat3::IDENTITY)
                    && g[0].model.frame.abs_diff_eq(m.frame, 0.02)
                    && (g[0].model.size - m.size).abs().max_element() <= 4. * self.tolerance_m
            });
            if let Some(g) = similar {
                g.push(piece)
            } else {
                groups.push(vec![piece])
            }
        }
        for mut group in groups {
            if group.len() >= 3 {
                let low = group
                    .iter()
                    .map(|p| p.model.center)
                    .fold(V::INFINITY, V::min);
                let high = group
                    .iter()
                    .map(|p| p.model.center)
                    .fold(V::NEG_INFINITY, V::max);
                let axis = (high - low).max_position();
                group.sort_by(|a, b| a.model.center[axis].total_cmp(&b.model.center[axis]));
                let fit = fit_group(&group, self, &mut budget, scan)?;
                out.candidates += 1;
                let score = fit.score(self.penalty_m2);
                if fit.coverage.iter().all(|x| x.max_gap_m <= x.limit_m)
                    && fit.cut_evidence.iter().all(CutEvidence::supported)
                    && fit.max_error_m <= self.tolerance_m
                    && score <= group.iter().map(|p| p.score).sum::<f64>()
                {
                    out.emit(&group, fit);
                    continue;
                }
            }
            for piece in &group {
                let one = std::slice::from_ref(piece);
                out.emit(one, fit_group(one, self, &mut budget, scan)?);
            }
        }
        out.support_comparisons = SUPPORT_BUDGET - budget;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blocks(xs: &[f64]) -> Cloud {
        let mut points = vec![];
        for &x in xs {
            for i in -1..=1 {
                for j in -1..=1 {
                    for k in -1..=1 {
                        if (i, j, k) != (0, 0, 0) {
                            points.push(V::new(x + i as f64, j as f64, k as f64))
                        }
                    }
                }
            }
        }
        Cloud {
            points,
            link_m: 1.1,
            tolerance_m: 0.01,
            penalty_m2: 0.001,
        }
    }
    #[test]
    fn shuffled_components_keep_array_and_dimensions() {
        let mut c = blocks(&[0., 4., 8., 12.]);
        let r = c.infer().unwrap();
        assert_eq!(r.selected_parameters, 9);
        assert_eq!(r.fits[0].pitch_m, Some(V::X * 4.));
        assert_eq!(r.fits[0].kind, Kind::Box);
        c.points.reverse();
        assert_eq!(c.infer().unwrap().source, r.source);
    }
    #[test]
    fn penalty_competes_with_geometric_error() {
        let mut c = blocks(&[0., 4., 8.005, 12.]);
        assert_eq!(c.infer().unwrap().fits.len(), 1);
        c.penalty_m2 = 0.;
        assert_eq!(c.infer().unwrap().fits.len(), 4);
        c.penalty_m2 = 1.;
        c.tolerance_m = 0.0001;
        assert_eq!(c.infer().unwrap().fits.len(), 4);
    }
    #[test]
    fn reverse_tests_have_a_hard_budget_and_exclude_hidden_faces() {
        let pts = blocks(&[0.]).points;
        let model = candidates(&pts).unwrap()[0];
        let mut budget = 1;
        assert!(model.coverage(&pts, 1., 0.01, &mut budget).is_err());
        assert_eq!(budget, 1);
        let step = Feature::Union {
            dimensions_m: V::ONE,
            offset_xz_m: [0.; 2],
        };
        let bore = Feature::Difference {
            radius_m: 0.25,
            offset_xz_m: [0.; 2],
        };
        // The two construction faces at y=1 are absent from the finished solids.
        assert_eq!(feature::distance(V::Y, V::ONE, step), 0.5);
        assert_eq!(feature::distance(V::Y, V::ONE, bore), 0.25);
        for f in [step, bore] {
            assert_eq!(feature::distance(V::Y + V::X * 0.75, V::ONE, f), 0.);
        }
    }
    #[test]
    fn pocket_surfaces_exclude_missing_caps_and_the_pilot_opening() {
        let cut = |pilot| Feature::Pocket {
            radius_m: 0.5,
            depth_m: 0.75,
            through_radius_m: pilot,
            offset_xz_m: [0.125, 0.],
        };
        let distance =
            |x, y, pilot| feature::distance(V::new(x + 0.125, y, 0.), V::ONE, cut(pilot));
        for pilot in [None, Some(0.25)] {
            assert_eq!(distance(0., 1., pilot), 0.5);
            assert_eq!(distance(0.375, 0.25, pilot), 0.);
            assert_eq!(distance(0.5, 0.75, pilot), 0.);
            assert_eq!(distance(0.75, 1., pilot), 0.);
            assert_eq!(distance(0., 0.25, pilot), pilot.unwrap_or_default());
            assert_eq!(distance(0., -1., pilot), pilot.unwrap_or_default());
        }
        assert_eq!(distance(0.25, -0.25, Some(0.25)), 0.);
        assert_eq!(distance(0.25, -0.25, None), 0.5);
        assert!(!cut(None).similar(cut(Some(0.25)), 1.));
    }
    #[test]
    fn blind_floor_comes_from_observations() {
        let data = include_str!("../../../artifacts/m10/planes/pocket.json");
        let fit = Cloud::parse(data).unwrap().infer_detailed().unwrap();
        let f = &fit.fits[0];
        let Some(Feature::Pocket {
            depth_m,
            through_radius_m: None,
            ..
        }) = f.feature
        else {
            panic!("expected a blind pocket");
        };
        assert!((depth_m - 0.021).abs() < 1e-8);
        assert!(f.cut_evidence[0].supported());
        assert!(f.cut_evidence[0].floor.is_some());
        assert!(f.cut_evidence[0].exit.is_none());
    }
    #[test]
    fn tilted_symmetric_solid_and_round_stock_are_order_independent() {
        let cases = [
            (
                include_str!("../../../artifacts/m10/planes/cube.json"),
                Kind::Box,
            ),
            (
                include_str!("../../../artifacts/m10/planes/roller.json"),
                Kind::Cylinder,
            ),
        ];
        for (data, kind) in cases {
            let mut c = Cloud::parse(data).unwrap();
            let r = c.infer_detailed().unwrap();
            let f = &r.fits[0];
            assert_eq!(f.kind, kind);
            assert!(f.rotation_deg.is_some());
            assert!(f.max_error_m < c.tolerance_m);
            assert!(f.coverage[0].max_gap_m < f.coverage[0].limit_m);
            c.points.reverse();
            assert_eq!(c.infer().unwrap().source, r.source);
        }
    }
    #[test]
    fn rejects_missing_support_mergers_and_oversize() {
        let mut c = blocks(&[0., 4.]);
        c.link_m = 2.1;
        assert!(c.infer().is_err());
        c.points = vec![V::ZERO; 8];
        assert!(c.infer().is_err());
        c.points = vec![V::ZERO; 4097];
        assert!(c.infer().is_err());
    }
}
