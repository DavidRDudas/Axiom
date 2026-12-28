//! Bounded construction histories. Coordinates are local to the base.
use super::*;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum Feature {
    Difference {
        radius_m: f64,
        offset_xz_m: [f64; 2],
    },
    Pocket {
        radius_m: f64,
        depth_m: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        through_radius_m: Option<f64>,
        offset_xz_m: [f64; 2],
    },
    Union {
        dimensions_m: V,
        offset_xz_m: [f64; 2],
    },
}
impl Feature {
    pub(super) fn similar(self, b: Self, tolerance: f64) -> bool {
        let shifts =
            |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()) <= tolerance;
        match (self, b) {
            (
                Self::Difference {
                    radius_m: r,
                    offset_xz_m: x,
                },
                Self::Difference {
                    radius_m: s,
                    offset_xz_m: y,
                },
            ) => (r - s).abs() <= tolerance && shifts(x, y),
            (
                Self::Union {
                    dimensions_m: r,
                    offset_xz_m: x,
                },
                Self::Union {
                    dimensions_m: s,
                    offset_xz_m: y,
                },
            ) => r.abs_diff_eq(s, tolerance) && shifts(x, y),
            (
                Self::Pocket {
                    radius_m: r,
                    depth_m: d,
                    through_radius_m: a,
                    offset_xz_m: x,
                },
                Self::Pocket {
                    radius_m: s,
                    depth_m: e,
                    through_radius_m: b,
                    offset_xz_m: y,
                },
            ) => {
                (r - s).abs() <= tolerance
                    && (d - e).abs() <= tolerance
                    && shifts(x, y)
                    && match (a, b) {
                        (None, None) => true,
                        (Some(v), Some(w)) => (v - w).abs() <= tolerance,
                        _ => false,
                    }
            }
            _ => false,
        }
    }
    pub(super) fn average(group: &[Piece]) -> Option<Self> {
        let mut size = V::ZERO;
        let mut shift = [0.; 2];
        let n = group.len() as f64;
        for p in group {
            let (v, offset) = match p.model.feature? {
                Self::Union {
                    dimensions_m,
                    offset_xz_m,
                } => (dimensions_m, offset_xz_m),
                Self::Difference {
                    radius_m,
                    offset_xz_m,
                } => (V::X * radius_m, offset_xz_m),
                Self::Pocket {
                    radius_m,
                    depth_m,
                    through_radius_m,
                    offset_xz_m,
                } => (
                    V::new(radius_m, depth_m, through_radius_m.unwrap_or_default()),
                    offset_xz_m,
                ),
            };
            size += v;
            for i in 0..2 {
                shift[i] += offset[i]
            }
        }
        let offset_xz_m = shift.map(|x| x / n);
        Some(match group[0].model.feature? {
            Self::Union { .. } => Self::Union {
                dimensions_m: size / n,
                offset_xz_m,
            },
            Self::Difference { .. } => Self::Difference {
                radius_m: size.x / n,
                offset_xz_m,
            },
            Self::Pocket {
                through_radius_m, ..
            } => Self::Pocket {
                through_radius_m: through_radius_m.map(|_| size.z / n),
                radius_m: size.x / n,
                depth_m: size.y / n,
                offset_xz_m,
            },
        })
    }
    pub(super) fn parameters(self) -> usize {
        match self {
            Self::Union { .. } => 5,
            Self::Difference { .. } => 3,
            Self::Pocket {
                through_radius_m, ..
            } => 4 + usize::from(through_radius_m.is_some()),
        }
    }
    pub(super) fn emit(self, i: usize, s: &mut String) -> String {
        let base = format!("box(width{i}, height{i}, depth{i})");
        let (offset, expr) = match self {
            Self::Difference {
                radius_m,
                offset_xz_m,
            } => {
                writeln!(s, "param bore{i} = {}", metres(radius_m)).unwrap();
                (
                    offset_xz_m,
                    format!(
                        "difference({base}, cylinder(bore{i}, 2 * height{i}, 48) | translate(shift{i}_x, 0, shift{i}_z))"
                    ),
                )
            }
            Self::Pocket {
                radius_m,
                depth_m,
                through_radius_m,
                offset_xz_m,
            } => {
                writeln!(s, "param bore{i} = {}", metres(radius_m)).unwrap();
                writeln!(s, "param cut_depth{i} = {}", metres(depth_m)).unwrap();
                let recess = format!(
                    "difference({base}, cylinder(bore{i}, 2 * cut_depth{i}, 48) | translate(shift{i}_x, height{i} / 2, shift{i}_z))"
                );
                let shape = if let Some(r) = through_radius_m {
                    writeln!(s, "param pilot{i} = {}", metres(r)).unwrap();
                    format!(
                        "difference({recess}, cylinder(pilot{i}, 2 * height{i}, 48) | translate(shift{i}_x, 0, shift{i}_z))"
                    )
                } else {
                    recess
                };
                (offset_xz_m, shape)
            }
            // Extend the upper operand to the base midplane. The external
            // profile is unchanged and Boolean inputs have positive overlap.
            Self::Union {
                dimensions_m,
                offset_xz_m,
            } => {
                for (name, v) in ["span", "rise", "length"]
                    .into_iter()
                    .zip(dimensions_m.to_array())
                {
                    writeln!(s, "param {name}{i} = {}", metres(v)).unwrap();
                }
                (
                    offset_xz_m,
                    format!(
                        "union({base}, box(span{i}, rise{i} + height{i} / 2, length{i}) | translate(shift{i}_x, (height{i} / 2 + rise{i}) / 2, shift{i}_z))"
                    ),
                )
            }
        };
        writeln!(
            s,
            "param shift{i}_x = {}\nparam shift{i}_z = {}",
            metres(offset[0]),
            metres(offset[1])
        )
        .unwrap();
        expr
    }
}

// Densest measured interior layer, shared by steps and counterbore shoulders.
pub(super) fn layer(mut levels: Vec<f64>, tol: f64) -> Option<f64> {
    levels.sort_by(f64::total_cmp);
    let (mut count, mut first, mut start) = (0, 0, 0);
    for j in 0..levels.len() {
        while levels[j] - levels[first] > 2. * tol {
            first += 1
        }
        if j + 1 - first > count {
            count = j + 1 - first;
            start = first
        }
    }
    if count < 8 {
        return None;
    }
    Some(levels[start..start + count].iter().sum::<f64>() / count as f64)
}

// A raised box must leave an exposed ledge on all four sides.
fn step(pts: &[V], outer: Model, tol: f64) -> Option<Model> {
    let h = outer.size.y * 0.5;
    let levels = pts
        .iter()
        .map(|p| p.y)
        .filter(|y| y.abs() < h - 3. * tol)
        .collect();
    let seam = layer(levels, tol)?;
    let mut lo = [V::INFINITY; 2];
    let mut hi = [V::NEG_INFINITY; 2];
    let mut support = [0; 2];
    for &p in pts {
        if (p.y - seam).abs() <= 2. * tol {
            continue;
        }
        let k = usize::from(p.y > seam);
        support[k] += 1;
        lo[k] = lo[k].min(p);
        hi[k] = hi[k].max(p);
    }
    if support.iter().any(|&n| n < 8) {
        return None;
    }
    hi[0].y = seam;
    lo[1].y = seam;
    for k in [0, 1] {
        let other = 1 - k;
        if ![0, 2]
            .iter()
            .all(|&a| lo[other][a] - lo[k][a] > 2. * tol && hi[k][a] - hi[other][a] > 2. * tol)
        {
            continue;
        }
        let center = (lo[k] + hi[k]) * 0.5;
        let delta = (lo[other] + hi[other]) * 0.5 - center;
        let flip = if k == 0 { 1. } else { -1. };
        let frame = outer.frame * DMat3::from_diagonal(V::new(1., flip, flip));
        let raised = hi[other] - lo[other];
        if raised.min_element() < 2. * tol {
            return None;
        }
        return Some(Model {
            center: outer.center + outer.frame * center,
            size: hi[k] - lo[k],
            frame,
            feature: Some(Feature::Union {
                dimensions_m: raised,
                offset_xz_m: [delta.x, delta.z * flip],
            }),
            kind: Kind::Box,
        });
    }
    None
}

pub(super) fn propose(pts: &[V], base: Model, tol: f64, calibrated: bool) -> Vec<Model> {
    let mut out = vec![];
    // Try the three possible extrusion axes. Canonicalize the remaining axes
    // by cyclic permutation so the construction is deterministic.
    for i in [1, 2, 0] {
        let perm = DMat3::from_cols(V::AXES[(i + 2) % 3], V::AXES[i], V::AXES[(i + 1) % 3]);
        let body = Model {
            frame: base.frame * perm,
            size: perm.transpose() * base.size,
            ..base
        };
        let local: Vec<_> = pts
            .iter()
            .map(|p| body.frame.transpose() * (*p - body.center))
            .collect();
        cuts::propose(&local, body, tol, calibrated, &mut out);
        out.extend(step(&local, body, tol));
    }
    out
}

// Distance to a box without one cap. Never count a hidden interface as evidence.
fn sides(p: V, h: V) -> f64 {
    let a = p.abs() - h;
    let side_x = V::new(a.x, a.y.max(0.), a.z.max(0.)).length();
    let side_z = V::new(a.x.max(0.), a.y.max(0.), a.z).length();
    side_x.min(side_z)
}
fn open_box(p: V, h: V, sign: f64) -> f64 {
    let a = p.abs() - h;
    let end = V::new(a.x.max(0.), p.y + sign * h.y, a.z.max(0.)).length();
    sides(p, h).min(end)
}
pub(super) fn distance(p: V, h: V, f: Feature) -> f64 {
    match f {
        Feature::Difference {
            radius_m: r,
            offset_xz_m: [x, z],
        } => {
            let inward = r - (p.x - x).hypot(p.z - z);
            let d = p.abs() - h;
            if inward > 0. {
                inward.hypot(d.y.max(0.))
            } else {
                super::box_distance(d).min((-inward).hypot(d.y.max(0.)))
            }
        }
        Feature::Pocket {
            radius_m,
            depth_m,
            through_radius_m,
            offset_xz_m: [x, z],
        } => {
            let rho = (p.x - x).hypot(p.z - z);
            let radial = rho - radius_m;
            let floor = h.y - depth_m;
            // Top face minus its disk, finite inner wall, and floor disk or annulus.
            let outside = (p.x.abs() - h.x).max(0.).hypot((p.z.abs() - h.z).max(0.));
            let top = (p.y - h.y).hypot(outside.max(-radial));
            let wall = radial.hypot((floor - p.y).max(p.y - h.y).max(0.));
            let inner = through_radius_m.unwrap_or_default() - rho;
            let shoulder = (p.y - floor).hypot(radial.max(inner).max(0.));
            let back = (p.y + h.y).hypot(outside.max(inner));
            let pilot = if through_radius_m.is_some() {
                inner.hypot((p.y - floor).max(-h.y - p.y).max(0.))
            } else {
                f64::INFINITY
            };
            sides(p, h)
                .min(top)
                .min(wall)
                .min(shoulder)
                .min(back)
                .min(pilot)
        }
        Feature::Union {
            dimensions_m,
            offset_xz_m: [x, z],
        } => {
            let b = dimensions_m * 0.5;
            let q = p - V::new(x, h.y + b.y, z);
            let outside = (p.x.abs() - h.x).max(0.).hypot((p.z.abs() - h.z).max(0.));
            let inside = (b.x - q.x.abs()).min(b.z - q.z.abs()).max(0.);
            let terrace = (p.y - h.y).hypot(outside.max(inside));
            open_box(p, h, 1.).min(open_box(q, b, -1.)).min(terrace)
        }
    }
}
