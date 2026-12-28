//! Orthographic charts, deterministic shelf packing and post-quantization checks.
use super::*;
const PAD: usize = 3;

#[derive(Clone, Copy, Default)]
pub(super) struct Face {
    pub uv: [U; 3],
    pub chart: usize,
    pub v_axis: V,
}
pub(super) struct Atlas {
    pub faces: Vec<Vec<Face>>,
    pub report: Value,
}
struct Chart {
    part: usize,
    ids: Vec<usize>,
    x: V,
    y: V,
    lo: U,
    span: U,
    at: U,
}
fn project(p: V, x: V, y: V) -> U {
    U::new(p.dot(x), p.dot(y))
}
fn intersect(a: [U; 3], b: [U; 3]) -> bool {
    for (p, q) in [(a, b), (b, a)] {
        for i in 0..3 {
            let d = p[(i + 1) % 3] - p[i];
            if q.iter().all(|&u| d.perp_dot(u - p[i]) <= 0.) {
                return false;
            }
        }
    }
    true
}
fn overlap(ids: &[usize], coords: impl Fn(usize) -> [U; 3], budget: &mut usize) -> Result<bool> {
    let mut list: Vec<_> = ids
        .iter()
        .map(|&i| {
            let t = coords(i);
            (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]), t)
        })
        .collect();
    list.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    for (i, &(lo, hi, t)) in list.iter().enumerate() {
        for &(a, b, q) in &list[i + 1..] {
            if a.x >= hi.x {
                break;
            }
            if *budget == 0 {
                return Err("UV overlap check exceeded pair budget".into());
            }
            *budget -= 1;
            if a.y < hi.y && b.y > lo.y && intersect(t, q) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
fn island(mut c: Chart, m: &Mesh, charts: &mut Vec<Chart>, budget: &mut usize) -> Result<()> {
    let coords = |i| m.triangle_points(i).map(|p| project(p, c.x, c.y));
    if c.ids.len() > 1 && overlap(&c.ids, coords, budget)? {
        let ids = c.ids.split_off(c.ids.len() / 2);
        let other = Chart { ids, ..c };
        island(c, m, charts, budget)?;
        return island(other, m, charts, budget);
    }
    let mut hi = U::NEG_INFINITY;
    c.lo = U::INFINITY;
    for &i in &c.ids {
        for u in coords(i) {
            hi = hi.max(u);
            c.lo = c.lo.min(u);
        }
    }
    c.span = hi - c.lo;
    if c.span.x > c.span.y {
        (c.x, c.y) = (c.y, -c.x);
        c.lo = U::new(c.lo.y, -hi.x);
        c.span = U::new(c.span.y, c.span.x);
    }
    charts.push(c);
    Ok(())
}
fn charts(part: usize, m: &Mesh, out: &mut Vec<Chart>, budget: &mut usize) -> Result<()> {
    let n = m.triangles().len();
    let mut neighbors = vec![[usize::MAX; 3]; n];
    let mut first = HashMap::<_, (usize, usize)>::new();
    let mut normals = Vec::with_capacity(n);
    let mut order = Vec::with_capacity(n);
    for (i, &t) in m.triangles().iter().enumerate() {
        for (k, (a, b)) in edges(t).into_iter().enumerate() {
            if let Some((j, h)) = first.remove(&key(a, b)) {
                neighbors[i][k] = j;
                neighbors[j][h] = i;
            } else {
                first.insert(key(a, b), (i, k));
            }
        }
        let [a, b, c] = m.triangle_points(i);
        let cross = (b - a).cross(c - a);
        normals.push(cross.normalize());
        order.push((cross.length_squared(), i));
    }
    if !first.is_empty() {
        return Err("UV input contains open edges".into());
    }
    order.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut seen = vec![false; n];
    for (_, start) in order {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let norm = normals[start];
        let mut ids = vec![start];
        let mut cursor = 0;
        while cursor < ids.len() {
            let i = ids[cursor];
            cursor += 1;
            for j in neighbors[i] {
                if !seen[j]
                    && normals[j].dot(norm) > 0.60
                    && normals[i].dot(normals[j]) > 0.55
                    && slot(m, i) == slot(m, j)
                {
                    seen[j] = true;
                    ids.push(j);
                }
            }
        }
        let x = norm.cross(V::AXES[norm.abs().min_position()]).normalize();
        island(
            Chart {
                part,
                ids,
                x,
                y: norm.cross(x),
                lo: U::ZERO,
                span: U::ZERO,
                at: U::ZERO,
            },
            m,
            out,
            budget,
        )?;
    }
    Ok(())
}
fn layout(charts: &mut [Chart], side: usize, scale: f64) -> bool {
    let (mut x, mut y, mut height) = (0usize, 0usize, 0usize);
    for c in charts {
        let [w, h] = c
            .span
            .to_array()
            .map(|d| ((scale * d).ceil().min(side as f64) as usize).max(1) + 2 * PAD);
        if w > side {
            return false;
        }
        if x + w > side {
            x = 0;
            y += height;
            height = 0;
        }
        if y + h > side {
            return false;
        }
        c.at = U::new((x + PAD) as f64, (y + PAD) as f64);
        height = height.max(h);
        x += w;
    }
    true
}

pub(super) fn unwrap(parts: &[Part], side: usize) -> Result<Atlas> {
    let mut all = vec![];
    let mut budget = 80_000_000;
    for (i, p) in parts.iter().enumerate() {
        charts(i, &p.mesh, &mut all, &mut budget)?;
    }
    all.sort_by(|a, b| {
        b.span
            .y
            .total_cmp(&a.span.y)
            .then(b.span.x.total_cmp(&a.span.x))
    });
    let mut scale = 0.;
    let mut hi = side as f64 / all[0].span.y;
    for _ in 0..28 {
        let s = (scale + hi) * 0.5;
        if layout(&mut all, side, s) {
            scale = s;
        } else {
            hi = s;
        }
    }
    if scale == 0. || !layout(&mut all, side, scale) {
        return Err(format!(
            "{} UV islands do not fit at {side}px with {PAD}px gutters, increase --textures",
            all.len()
        ));
    }
    let mut faces: Vec<_> = parts
        .iter()
        .map(|p| vec![Face::default(); p.mesh.triangles().len()])
        .collect();
    let mut area = 0.;
    let mut subpixel = 0;
    let mut stretch = 1f64;
    for (id, c) in all.iter().enumerate() {
        let mesh = &parts[c.part].mesh;
        for &i in &c.ids {
            let tri = mesh.triangle_points(i);
            let uv = tri.map(|p| {
                ((c.at + (project(p, c.x, c.y) - c.lo) * scale) / side as f64)
                    .as_vec2()
                    .as_dvec2()
            });
            let [a, b, d] = uv;
            let size = (b - a).perp_dot(d - a) * 0.5;
            if size <= 0.
                || uv
                    .iter()
                    .any(|v| !v.is_finite() || v.min_element() < 0. || v.max_element() > 1.)
            {
                return Err(format!(
                    "UV precision loss at {} triangle {i}, recenter or simplify",
                    parts[c.part].name
                ));
            }
            area += size;
            stretch = stretch.max(1. / normal(tri).dot(c.x.cross(c.y)));
            if size * ((side * side) as f64) < 1. {
                subpixel += 1;
            }
            faces[c.part][i] = Face {
                uv,
                chart: id,
                v_axis: c.y,
            };
        }
        if overlap(&c.ids, |i| faces[c.part][i].uv, &mut budget)? {
            return Err("UV overlap after f32 conversion".into());
        }
    }
    Ok(Atlas {
        faces,
        report: json!({"islands":all.len(),"padding_px":PAD,"coverage":area,"subpixel_triangles":subpixel,
    "projected_texels_per_m":scale,"max_projective_stretch":stretch,"overlapping_pairs":0,"resolution":side}),
    })
}

#[test]
fn six_charts_and_quantized_validation() {
    let part = Part {
        name: "solid".into(),
        mesh: axiom_geometry::cuboid(V::ONE).unwrap(),
    };
    let uv = unwrap(&[part], 128).unwrap();
    assert_eq!(uv.report["islands"], 6);
    assert!(uv.report["coverage"].as_f64().unwrap() > 0.25);
    let t = [U::ZERO, U::X, U::Y];
    assert!(intersect(t, t));
    assert!(!intersect(t, [U::X, U::ONE, U::Y]));
    let m = Part {
        name: "torus".into(),
        mesh: axiom_geometry::torus(1., 0.3, 64, 32).unwrap(),
    };
    assert!(unwrap(&[m], 256).is_ok());
}
