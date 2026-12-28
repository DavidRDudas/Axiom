use super::*;
use std::f64::consts::{PI, TAU};

fn positive(d: &[f64]) -> Result<()> {
    if d.iter().any(|&v| !v.is_finite() || v <= 0.) {
        Err("dimensions must be positive and finite".into())
    } else {
        Ok(())
    }
}
pub(crate) fn segments(n: usize) -> Result<()> {
    if !(3..=4096).contains(&n) {
        Err("segments must be 3..4096".into())
    } else {
        Ok(())
    }
}

pub fn cuboid(size: Point) -> Result<Mesh> {
    positive(&size.to_array())?;
    let h = size * 0.5;
    cuboid_bounds(-h, h)
}

// Construct a pair of planes with one final rounding when both inputs
// have short decimal representations. No proximity test or welding.
fn placed_planes(center: f64, half: f64) -> (f64, f64) {
    let binary = (center - half, center + half);
    if center == 0. || center.abs() == half {
        return binary;
    }
    let mut scale = 1.;
    for _ in 0..=15 {
        let c = (center * scale).round();
        let h = (half * scale).round();
        // Both integers, their sum/difference and powers of ten are exact.
        // Below 2^51 the grid spacing also exceeds one input ulp.
        if c.abs().max(h) >= 2_251_799_813_685_248. {
            break;
        }
        if c / scale == center && h / scale == half {
            return ((c - h) / scale, (c + h) / scale);
        }
        scale *= 10.;
    }
    binary
}

impl Mesh {
    /// Source-language placement of a centred box. Recognize the complete
    /// template before reconstructing its planes. General affine transforms
    /// and already offset geometry retain ordinary binary64 translation.
    pub fn translated(&self, offset: Point) -> Result<Self> {
        let p = self.positions();
        if p.len() == 8 && self.triangles() == BOX_FACES {
            let half = p[7];
            if half.cmpgt(Point::ZERO).all()
                && p.iter().enumerate().all(|(i, v)| {
                    (0..3).all(|k| v[k] == if i & (1 << k) == 0 { -half[k] } else { half[k] })
                })
            {
                let mut lo = Point::ZERO;
                let mut hi = Point::ZERO;
                for k in 0..3 {
                    (lo[k], hi[k]) = placed_planes(offset[k], half[k]);
                }
                return self.with_positions(box_vertices(lo, hi));
            }
        }
        self.transformed(Transform::from_translation(offset))
    }
}

pub(crate) const BOX_FACES: [Triangle; 12] = [
    [0, 2, 3],
    [0, 3, 1],
    [4, 5, 7],
    [4, 7, 6],
    [0, 4, 6],
    [0, 6, 2],
    [1, 3, 7],
    [1, 7, 5],
    [0, 1, 5],
    [0, 5, 4],
    [2, 6, 7],
    [2, 7, 3],
];

/// Set planes directly, avoiding a subtract/add round trip through the centre.
pub fn cuboid_bounds(min: Point, max: Point) -> Result<Mesh> {
    if !min.cmplt(max).all() {
        return Err("box bounds require minimum below maximum on every axis".into());
    }
    // Each new solid has its own index identity for translation caching.
    Mesh::with_indices(box_vertices(min, max), Arc::from(BOX_FACES))
}

fn box_vertices(min: Point, max: Point) -> Vec<Point> {
    (0..8)
        .map(|i| {
            Point::new(
                if i & 1 == 0 { min.x } else { max.x },
                if i & 2 == 0 { min.y } else { max.y },
                if i & 4 == 0 { min.z } else { max.z },
            )
        })
        .collect()
}

// Walk a meridian with the interior on the left. A zero radius is a single pole.
pub(crate) fn lathe(profile: &[Point2], n: usize, closed: bool) -> Result<Mesh> {
    segments(n)?;
    if profile.len() > MAX_TRIANGLES / (2 * n) {
        return Err("profile exceeds triangle budget".into());
    }
    // A regular polygonal prism has identical transverse coordinates on
    // reflected edges. Construct its octants by symmetry so axes meet
    // exactly, including after quarter-turn rotations.
    let regular = n.is_multiple_of(4)
        && !closed
        && profile.len() == 4
        && profile[0].x == 0.
        && profile[3].x == 0.
        && profile[0].y == profile[1].y
        && profile[1].x == profile[2].x
        && profile[2].y == profile[3].y;
    let mut circle = Vec::with_capacity(n);
    if regular {
        // A quarter turn is just a signed permutation. Preserve the
        // exact reflected coordinates used by the Boolean paths.
        let q = n / 4;
        circle.extend((0..q).map(|j| symmetric_direction(j, n)));
        for i in 0..3 * q {
            let (s, c) = circle[i];
            circle.push((c, -s));
        }
    } else {
        circle.extend((0..n).map(|j| (TAU * j as f64 / n as f64).sin_cos()));
    }
    let mut v = Vec::with_capacity(profile.len() * n);
    let mut bases = Vec::with_capacity(profile.len());
    for p in profile {
        bases.push(v.len() as u32);
        if p.x == 0. {
            v.push(Point::Y * p.y)
        } else {
            for &(s, c) in &circle {
                v.push(Point::new(p.x * c, p.y, -p.x * s));
            }
        }
    }
    let idx = |i: usize, j: usize| {
        bases[i]
            + if profile[i].x == 0. {
                0
            } else {
                (j % n) as u32
            }
    };
    let mut t = Vec::with_capacity(2 * n * (profile.len() - usize::from(!closed)));
    for i in 0..profile.len() - usize::from(!closed) {
        let k = (i + 1) % profile.len();
        for j in 0..n {
            let (a, b, c, d) = (idx(i, j), idx(i, j + 1), idx(k, j + 1), idx(k, j));
            if a != b {
                t.push([a, b, c]);
            }
            if c != d {
                t.push([a, c, d]);
            }
        }
    }
    Mesh::new(v, t)
}

fn symmetric_direction(j: usize, n: usize) -> (f64, f64) {
    let q = n / 4;
    let t = j % q;
    let (s, c) = if 2 * t == q {
        let d = std::f64::consts::FRAC_1_SQRT_2;
        (d, d)
    } else {
        (TAU * t.min(q - t) as f64 / n as f64).sin_cos()
    };
    let (s, c) = if 2 * t > q { (c, s) } else { (s, c) };
    match j / q {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

pub fn cylinder(radius: f64, height: f64, n: usize) -> Result<Mesh> {
    positive(&[radius, height])?;
    let h = height / 2.;
    lathe(
        &[[0., -h], [radius, -h], [radius, h], [0., h]].map(Point2::from_array),
        n,
        false,
    )
}

pub fn cone(radius: f64, height: f64, n: usize) -> Result<Mesh> {
    positive(&[radius, height])?;
    let h = height / 2.;
    lathe(
        &[[0., -h], [radius, -h], [0., h]].map(Point2::from_array),
        n,
        false,
    )
}

pub fn sphere(radius: f64, n: usize, rings: usize) -> Result<Mesh> {
    positive(&[radius])?;
    segments(rings)?;
    let mut p = vec![Point2::new(0., -radius)];
    for i in 1..rings {
        let (s, c) = (PI * i as f64 / rings as f64).sin_cos();
        p.push(Point2::new(s, -c) * radius);
    }
    p.push(Point2::new(0., radius));
    lathe(&p, n, false)
}

pub fn torus(major: f64, minor: f64, n: usize, sides: usize) -> Result<Mesh> {
    positive(&[major, minor])?;
    segments(sides)?;
    if major <= minor {
        return Err("torus major radius must exceed tube radius".into());
    }
    let p: Vec<_> = (0..sides)
        .map(|i| {
            let (s, c) = (TAU * i as f64 / sides as f64).sin_cos();
            Point2::new(major + minor * c, minor * s)
        })
        .collect();
    lathe(&p, n, true)
}

#[test]
fn construction_limits() {
    assert!(sphere(1., 4096, 4096).is_err());
    assert!(torus(1., 1., 32, 12).is_err());
    assert!(cylinder(-1., 1., 10).is_err());
    assert!(cone(f64::NAN, 1., 3).is_err());
    assert!(Mesh::new(vec![], vec![[0; 3]]).is_err());
    assert!(
        cuboid(Point::ONE)
            .unwrap()
            .transformed(Transform::from_scale(Point::ZERO))
            .is_err()
    );
}
