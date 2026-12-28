//! Oblique rays provide lower bounds on the volume of empty space in a
//! recess. In face coordinates they are affine functions of penetration.
use super::*;
use glam::DVec2 as P;

const DIRECTIONS: usize = 24;
const MAX_RAYS: usize = 8192;

#[derive(Debug, Serialize)]
pub struct ObliqueFit {
    pub eyes: usize,
    pub tilted_returns: usize,
    pub bracket_m: [f64; 2],
    pub wall: Option<InnerWall>,
}

#[derive(Debug, Serialize)]
pub struct InnerWall {
    pub offset_m: f64,
    pub shift_m: f64,
    pub ledge_probe_m: f64,
    pub entry_uv_m: Vec<P>,
    pub floor_uv_m: Vec<P>,
    pub oblique_floor_views: usize,
    pub oblique_floor_hits: usize,
    pub tested_deep_rays: usize,
    pub initial_blocked: usize,
    pub fitted_blocked: usize,
    pub ledge_agreement: usize,
}

struct Beam {
    eye: usize,
    tilted: bool,
    uv: P,
    slope: P,
    depth: f64,
}
impl Beam {
    fn at(&self, d: f64) -> P {
        self.uv + self.slope * d
    }
}

impl Face {
    fn beams(
        &self,
        cut: &SideCut,
        side: &Scan,
        extra: &Scan,
        limit: P,
        body: &Housing,
    ) -> Vec<Beam> {
        let up = self.frame.y_axis;
        let n = cut.outward;
        let tangent = n.cross(up);
        let basis = |v: V| P::new(v.dot(tangent), v.dot(up));
        let mut beams = Vec::new();
        for (tilted, scan) in [(false, side), (true, extra)] {
            let mut views: Vec<_> = scan
                .frames
                .iter()
                .filter(|f| {
                    let cos = -n.dot(f.forward);
                    if tilted {
                        (40f64.to_radians().cos()..=10f64.to_radians().cos()).contains(&cos)
                    } else {
                        cos > 0.96
                    }
                })
                .collect();
            views.sort_by(|a, b| order(&a.origin_m, &b.origin_m));
            for (eye, f) in views.iter().enumerate() {
                let origin = f.origin_m - cut.entry_m;
                let front = origin.dot(n);
                if front <= 0. {
                    continue;
                }
                for i in f.indices() {
                    let ray = f.direction(i);
                    let cos = -n.dot(ray);
                    if cos < 0.7 {
                        continue;
                    }
                    let slope = basis(ray) / cos;
                    let uv = basis(origin) + slope * front;
                    let depth = f.depth_mm[i] * cos / 1000. - front;
                    if uv.abs().cmple(limit).all()
                        && depth > 2. * self.t
                        && depth < self.extent - body.recess.radius_m - 0.5 * self.t
                    {
                        beams.push(Beam {
                            eye,
                            tilted,
                            uv,
                            slope,
                            depth,
                        })
                    }
                }
            }
        }
        // Deterministic, evenly spaced subsample after sorting the cameras.
        if beams.len() > MAX_RAYS {
            let len = beams.len();
            let mut i = 0;
            beams.retain(|_| {
                let keep = (i + 1) * MAX_RAYS / len > i * MAX_RAYS / len;
                i += 1;
                keep
            });
        }
        beams
    }

    pub(super) fn oblique(
        &self,
        cut: &mut SideCut,
        bracket: [f64; 2],
        side: &Scan,
        extra: &Scan,
        body: &Housing,
    ) {
        let Some(profile) = cut.profile.as_ref() else {
            return;
        };
        let t = self.t;
        let bounds = P::from_array(bracket);
        let size = P::new(cut.width_m, cut.span_m);
        let rays = self.beams(cut, side, extra, size.max(bounds) * 0.5 + P::splat(t), body);
        let mut counts = BTreeMap::new();
        for b in rays.iter().filter(|b| b.tilted) {
            *counts.entry(b.eye).or_insert(0usize) += 1;
        }
        let eyes = counts.values().filter(|&&n| n >= 4).count();
        if eyes < 2 {
            return;
        }
        let mut fit = ObliqueFit {
            eyes,
            tilted_returns: counts.values().sum(),
            bracket_m: bracket,
            wall: None,
        };
        // Noisy mixed edge pixels make a deep-return-only outline too
        // narrow. Retain more of the bracket estimate at high dispersion.
        let blend = (cut.backing_mad_m / t - 0.15).clamp(0., 0.5);
        let mut dim = size.lerp(bounds.max(size), blend);
        if profile.fillet_m == 0. && (cut.kind != "circular" || profile.step.is_none()) {
            if let Some((step, wall, outer)) = fit_wall(&rays, cut, dim, t) {
                dim = outer;
                cut.kind = if dim.min_element() < 0.6 * dim.max_element() {
                    "slot"
                } else {
                    "rectangular"
                };
                let p = cut.profile.as_mut().unwrap();
                p.step = Some(step);
                p.corner_m = 0.;
                fit.wall = Some(wall);
            } else if profile.step.is_none() {
                if cut.kind == "circular" {
                    let diameter = 0.5 * (dim.x + dim.y);
                    dim = P::splat(diameter);
                    cut.profile.as_mut().unwrap().corner_m = diameter * 0.5;
                }
            } else {
                dim = size
            }
        } else {
            dim = size
        }
        cut.width_m = dim.x;
        cut.span_m = dim.y;
        cut.oblique = Some(fit);
    }
}

fn direction(j: usize) -> P {
    P::from_angle(-std::f64::consts::TAU * j as f64 / DIRECTIONS as f64)
}

// A convex support envelope at a given axial station. Resample about a
// common interior point so corresponding vertices preserve their order.
fn envelope(
    rays: &[&Beam],
    station: f64,
    centre: P,
    limit: P,
    t: f64,
    noise: f64,
) -> Option<Vec<P>> {
    let mut planes = Vec::new();
    for k in 0..DIRECTIONS {
        let n = direction(k);
        let cap = q(rays.iter().map(|b| b.at(station).dot(n)).collect(), 98) + (0.55 + noise) * t;
        let bound = if k.is_multiple_of(DIRECTIONS / 4) {
            cap.min(n.abs().dot(limit))
        } else {
            cap
        };
        let h = bound - n.dot(centre);
        if h < 0.65 * t {
            return None;
        }
        planes.push((n, h))
    }
    let mut ring = Vec::new();
    for k in 0..DIRECTIONS {
        let d = direction(k);
        let scale = planes
            .iter()
            .filter_map(|&(n, h)| {
                let c = n.dot(d);
                if c > 1e-6 { Some(h / c) } else { None }
            })
            .fold(f64::INFINITY, f64::min);
        // A small circular blend avoids collinear cap edges after serialization.
        ring.push(centre + d * (0.98 * scale + 0.02 * 0.65 * t))
    }
    Some(ring)
}

fn inside(poly: &[P], p: P) -> bool {
    poly.iter()
        .enumerate()
        .all(|(i, &a)| (poly[(i + 1) % poly.len()] - a).perp_dot(p - a) <= 1e-12)
}

fn fit_wall(data: &[Beam], cut: &SideCut, dim: P, t: f64) -> Option<(WallStep, InnerWall, P)> {
    let prior = cut.profile.as_ref()?.step.as_ref();
    let floor = cut.depth_m;
    let near: Vec<_> = data
        .iter()
        .filter(|b| {
            b.depth > 2.5 * t && b.depth < floor - 3. * t && b.uv.abs().cmplt(dim * 0.5).all()
        })
        .map(|b| b.depth)
        .collect();
    if near.len() < 24 {
        return None;
    }
    let noise = (cut.backing_mad_m / t - 0.15).clamp(0., 0.8) * 0.25;
    let ledge = prior.map_or_else(|| q(near, 50), |s| s.depth_m) + noise * t;
    if floor - ledge < 3. * t {
        return None;
    }
    let half = dim * 0.5 + P::splat(0.75 * t);
    let mut deep = Vec::new();
    let mut shallow = Vec::new();
    let mut views = BTreeMap::new();
    for b in data {
        if !b.uv.abs().cmple(half).all() {
            continue;
        }
        if (b.depth - floor).abs() <= 1.5 * t {
            deep.push(b);
            views.entry((b.tilted, b.eye)).or_insert([0usize; 2])[0] += 1;
        } else if (b.depth - ledge).abs() <= 1.25 * t {
            views.entry((b.tilted, b.eye)).or_insert([0usize; 2])[1] += 1;
            shallow.push(b)
        }
    }
    let count = |tilted| {
        views
            .iter()
            .filter(|&(&(flag, _), &n)| flag == tilted && n[0] >= 5 && n[1] >= 5)
            .count()
    };
    if count(true) < 2 || count(false) < 2 || deep.len() < 40 || shallow.len() < 24 {
        return None;
    }
    let mut centre = P::ZERO;
    let mut extent = P::ZERO;
    for k in 0..2 {
        let values = |p| q(deep.iter().map(|b| b.at(ledge)[k]).collect(), p);
        centre[k] = 0.5 * (values(5) + values(95));
        extent[k] = values(98).max(-values(2));
    }
    let outer = dim
        .max((extent + P::splat((0.85 + noise) * t)) * 2.)
        .min(dim + P::splat((2. + 2. * noise) * t));
    let limit = outer * 0.5 - P::splat(0.3 * t);

    let initial_blocked = deep
        .iter()
        .filter(|b| {
            let hit = if let Some(s) = prior {
                [s.depth_m, floor].into_iter().any(|d| {
                    let p = b.at(d);
                    (p.y - s.inner_shift_m).abs() > s.inner_span_m * 0.5
                        || p.x.abs() > s.inner_width_m * 0.5
                })
            } else {
                false
            };
            hit || b
                .uv
                .abs()
                .cmpgt(0.5 * P::new(cut.width_m, cut.span_m))
                .any()
        })
        .count();
    // Wider polygons keep more valid rays clear but can destroy
    // evidence for the ledge. Score both populations separately.
    let mut best = None;
    let mut loss = f64::INFINITY;
    for extra in [0., noise, 2. * noise] {
        let Some(entry) = envelope(&deep, ledge, centre, limit, t, extra) else {
            continue;
        };
        let Some(base) = envelope(&deep, floor, centre, limit, t, extra) else {
            continue;
        };
        let blocked = deep
            .iter()
            .filter(|b| {
                !inside(&entry, b.at(ledge))
                    || !inside(&base, b.at(floor))
                    || b.uv.abs().cmpgt(outer * 0.5).any()
            })
            .count();
        let agree = shallow
            .iter()
            .filter(|b| !inside(&entry, b.at(ledge)) && b.uv.abs().cmple(outer * 0.5).all())
            .count();
        if agree * 3 < shallow.len()
            || blocked * 3 > deep.len()
            || prior.is_some() && blocked > initial_blocked
        {
            continue;
        }
        let value =
            2.5 * blocked as f64 / deep.len() as f64 + 1. - agree as f64 / shallow.len() as f64;
        if value < loss {
            best = Some((entry, base, blocked, agree));
            loss = value;
        }
    }
    let (entry, base, fitted_blocked, ledge_agreement) = best?;
    let mut max = P::splat(f64::NEG_INFINITY);
    let mut min = -max;
    for &p in entry.iter().chain(&base) {
        max = max.max(p);
        min = min.min(p);
    }
    let span = max - min;
    let ledge_probe_m = if max.x < -min.x {
        0.5 * (outer.x / 2. + max.x)
    } else {
        0.5 * (min.x - outer.x / 2.)
    };
    let wall = InnerWall {
        offset_m: centre.x,
        shift_m: centre.y,
        ledge_probe_m,
        entry_uv_m: entry,
        floor_uv_m: base,
        oblique_floor_views: count(true),
        oblique_floor_hits: deep.iter().filter(|b| b.tilted).count(),
        tested_deep_rays: deep.len(),
        initial_blocked,
        fitted_blocked,
        ledge_agreement,
    };
    let step = WallStep {
        depth_m: ledge,
        inner_width_m: span.x,
        inner_span_m: span.y,
        inner_shift_m: centre.y,
        ledge_returns: shallow.len(),
        deep_returns: deep.len(),
        paired_views: count(true) + count(false),
        retained_ledge: 0,
    };
    Some((step, wall, outer))
}

impl InnerWall {
    pub(super) fn write_inner(&self, s: &mut String, i: usize, place: &str) {
        let points = self.entry_uv_m.iter().chain(&self.floor_uv_m);
        let span = points
            .clone()
            .copied()
            .fold(P::splat(f64::NEG_INFINITY), P::max)
            - points.copied().fold(P::splat(f64::INFINITY), P::min);
        let ring = |points: &[P]| {
            let mut out = String::new();
            for p in points {
                write!(
                    out,
                    ",rise{i} * {:.12},inset{i} * {:.12}",
                    (self.shift_m - p.y) / span.y,
                    (self.offset_m - p.x) / span.x
                )
                .unwrap();
            }
            out
        };
        writeln!(s, "param drift{i} = {}", metres(self.offset_m)).unwrap();
        let a = ring(&self.entry_uv_m);
        let b = ring(&self.floor_uv_m);
        writeln!(s,"inner{i} = loft({DIRECTIONS},-reach{i}{b},-ledge{i} * 0.999{a}) | rotate(0deg,0deg,-90deg) | translate(0,shift{i},drift{i}){place}").unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BODY: &str = include_str!("../../../../../artifacts/m10/oblique/offset-body.json");
    const SIDE: &str = include_str!("../../../../../artifacts/m10/oblique/offset-side.json");
    const EXTRA: &str = include_str!("../../../../../artifacts/m10/oblique/offset-oblique.json");

    fn fit(side: &str, extra: &str) -> Result<Housing> {
        Scan::parse_recesses(BODY)?
            .infer_housing()?
            .with_oblique_views(&Scan::parse_recesses(side)?, &Scan::parse_recesses(extra)?)
    }
    #[test]
    fn oblique_walls_are_offset_tapered_and_order_independent() {
        let a = fit(SIDE, EXTRA).unwrap();
        let reverse = |s: &str| {
            let mut v: serde_json::Value = serde_json::from_str(s).unwrap();
            v["views"].as_array_mut().unwrap().reverse();
            v.to_string()
        };
        let b = fit(&reverse(SIDE), &reverse(EXTRA)).unwrap();
        assert_eq!(a.source, b.source);
        assert_eq!(a.samples, b.samples);
        assert_eq!(
            serde_json::to_value(&a.sides).unwrap(),
            serde_json::to_value(&b.sides).unwrap()
        );
        let sides = a.sides.unwrap();
        assert_eq!(sides.cuts.len(), 4);
        for (i, c) in sides.cuts.iter().enumerate() {
            let wall = c.oblique.as_ref().and_then(|o| o.wall.as_ref());
            if i >= 2 {
                assert!(wall.is_none());
                continue;
            }
            let sign = if i == 0 { 1. } else { -1. };
            let w = wall.unwrap();
            assert!((w.offset_m - sign * 0.003).abs() < 0.001);
            assert!((w.shift_m - sign * 0.002).abs() < 0.001);
            assert!(w.oblique_floor_views >= 2 && w.fitted_blocked < w.initial_blocked);
            assert_ne!(w.entry_uv_m, w.floor_uv_m);
            for ring in [&w.entry_uv_m, &w.floor_uv_m] {
                assert_eq!(ring.len(), DIRECTIONS);
                assert!(inside(ring, P::new(w.offset_m, w.shift_m)));
                assert!(!inside(ring, P::new(w.ledge_probe_m, 0.)));
                assert!(
                    ring.iter()
                        .all(|p| p.x.abs() < c.width_m / 2. && p.y.abs() < c.span_m / 2.)
                );
            }
        }
    }
    #[test]
    fn oblique_rejects_reused_and_sparse_evidence() {
        assert!(fit(SIDE, SIDE).is_err());
        let mut v: serde_json::Value = serde_json::from_str(EXTRA).unwrap();
        v["views"][1] = v["views"][0].clone();
        assert!(fit(SIDE, &v.to_string()).is_err());
        v["views"].as_array_mut().unwrap().truncate(1);
        assert!(fit(SIDE, &v.to_string()).is_err());
    }
}
