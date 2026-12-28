//! Locate circular discontinuities on either broad face. The endpoint of a
//! long jump can be background, so interpolate ray positions at the face.
use super::*;

#[derive(Debug)]
struct Rim {
    center: V,
    radius: f64,
    side: f64,
    edges: usize,
}
fn at(eye: V, p: V, height: f64) -> Option<V> {
    let delta = p - eye;
    if delta.y.abs() < 1e-12 {
        return None;
    }
    let k = (height - eye.y) / delta.y;
    (k > 0.).then_some(eye + delta * k)
}
fn rims(obs: &[Ray], h: V, t: f64, link: f64, side: f64) -> Result<Vec<Rim>> {
    let mut edges = Vec::new();
    let height = side * h.y;
    for ray in obs {
        let a = ray.p;
        if (a.y - height).abs() > t
            || (ray.eye.y - height) * side <= 0.
            || radial(ray.eye - a) > (ray.eye.y - height).abs() * 0.7
        {
            continue;
        }
        for b in ray.neighbors.iter().flatten().copied() {
            if (height - b.y) * side < 4. * t {
                continue;
            }
            let Some(q) = at(ray.eye, b, height) else {
                continue;
            };
            if q.x.abs() > h.x - 2. * t || q.z.abs() > h.z - 2. * t || radial(q - a) > link {
                continue;
            }
            let mid = (q + a) * 0.5;
            edges.push(Edge {
                mid,
                upper: a,
                wall: false,
                eye: ray.eye,
            });
            if edges.len() > 3072 {
                return Err("more than 3072 rim transitions per face".into());
            }
        }
    }
    let mut out = Vec::new();
    edges.sort_by(|a, b| order(&a.mid, &b.mid).then(order(&a.eye, &b.eye)));
    let mut seen = vec![false; edges.len()];
    for i in 0..edges.len() {
        if seen[i] {
            continue;
        }
        seen[i] = true;
        let mut group = vec![edges[i]];
        let mut j = 0;
        while j < group.len() {
            for (k, b) in edges.iter().enumerate() {
                if !seen[k] && radial(group[j].mid - b.mid) <= link {
                    seen[k] = true;
                    group.push(*b)
                }
            }
            j += 1;
        }
        if group.len() < 8 {
            continue;
        }
        if group.len() < 18 {
            return Err("too few rim transitions on plate".into());
        }
        let mut lo = group[0].mid;
        let mut hi = lo;
        for e in &group {
            lo = lo.min(e.mid);
            hi = hi.max(e.mid)
        }
        let (center, radius) = circle(&group, (lo + hi) * 0.5, t)?;
        let mut sectors = 0u16;
        let mut eyes = Vec::new();
        let mut supported = 0;
        for e in &group {
            if (radial(e.mid - center) - radius).abs() <= link * 0.5 {
                sectors |= sector(e.mid - center);
                if !eyes.contains(&e.eye) {
                    eyes.push(e.eye)
                }
                supported += 1;
            }
        }
        if sectors.count_ones() < 12
            || eyes.len() < 2
            || supported * 10 < 9 * group.len()
            || radius < 6. * t
        {
            return Err("weak or non-circular plate rim".into());
        }
        out.push(Rim {
            center,
            radius,
            side,
            edges: group.len(),
        });
        if out.len() > 12 {
            return Err("over 12 plate openings per face".into());
        }
    }
    Ok(out)
}

// A depth return must actually pass both circles with a margin. Pixels
// without a return cannot witness free space.
fn passage(obs: &[Ray], h: f64, c: V, r: f64, t: f64, side: f64) -> Result<usize> {
    let mut count = 0;
    let mut eyes = Vec::new();
    let mut sectors = 0u16;
    for ray in obs {
        if ray.eye.y * side <= h || ray.p.y * side >= -h - 3. * t {
            continue;
        }
        let Some(a) = at(ray.eye, ray.p, side * h) else {
            continue;
        };
        let Some(b) = at(ray.eye, ray.p, -side * h) else {
            continue;
        };
        if radial(a - c).max(radial(b - c)) < r - 2. * t {
            count += 1;
            sectors |= sector((a + b) * 0.5 - c);
            if !eyes.contains(&ray.eye) {
                eyes.push(ray.eye)
            }
        }
    }
    if count < 8 || eyes.len() < 2 || sectors.count_ones() < 4 {
        return Err(format!(
            "through-hole needs observed background past both rims from each side, found {count} rays in {} views",
            eyes.len()
        ));
    }
    Ok(count)
}
fn floor(obs: &[Ray], rim: &Rim, h: f64, t: f64) -> Result<(f64, usize)> {
    let mut depths = Vec::new();
    let mut eyes = Vec::new();
    let mut sectors = 0u16;
    for ray in obs {
        if ray.eye.y * rim.side <= h || radial(ray.p - rim.center) > rim.radius * 0.6 {
            continue;
        }
        let Some(entry) = at(ray.eye, ray.p, rim.side * h) else {
            continue;
        };
        if radial(entry - rim.center) > rim.radius - t {
            continue;
        }
        if ray.p.y * rim.side < -h - 3. * t {
            return Err("background ray without a matched exit rim".into());
        }
        depths.push(h - ray.p.y * rim.side);
        sectors |= sector(ray.p - rim.center);
        if !eyes.contains(&ray.eye) {
            eyes.push(ray.eye)
        }
    }
    if depths.len() < 16 || sectors.count_ones() < 10 || eyes.len() < 2 {
        return Err("no supported pocket floor or matched exit".into());
    }
    let depth = median(depths.clone());
    if depth < 6. * t || depth > 2. * h - 4. * t || depths.iter().any(|d| (d - depth).abs() > t) {
        return Err("unresolved floor or residual plate thickness".into());
    }
    Ok((depth, depths.len()))
}
fn cut(obs: &[Ray], rim: &Rim, exit: Option<&Rim>, h: V, t: f64, link: f64) -> Result<Opening> {
    let (depth, floor_points) = if exit.is_some() {
        (2. * h.y, 0)
    } else {
        floor(obs, rim, h.y, t)?
    };
    let mut wall = Vec::new();
    for ray in obs {
        let d = h.y - rim.side * ray.p.y;
        if d > 2. * t
            && d < depth - 2. * t
            && (radial(ray.p - rim.center) - rim.radius).abs() < link * 0.5
        {
            wall.push(Edge {
                mid: ray.p,
                upper: ray.p,
                eye: ray.eye,
                wall: true,
            });
        }
    }
    if wall.len() < 24 {
        return Err("insufficient observed circular wall".into());
    }
    let (mut c, r) = circle(&wall, rim.center, t)?;
    c.y = 0.;
    let mut halves = [0u16; 2];
    for e in &wall {
        if (radial(e.mid - c) - r).abs() > t {
            return Err("non-cylindrical wall or inconsistent pose".into());
        }
        let far = h.y - rim.side * e.mid.y > 0.5 * depth;
        halves[usize::from(far)] |= sector(e.mid - c);
    }
    if halves.iter().any(|s| s.count_ones() < 6) {
        return Err("wall coverage missing near entry or end".into());
    }
    for ring in std::iter::once(rim).chain(exit) {
        if radial(c - ring.center) + (r - ring.radius).abs() > link * 0.5 {
            return Err("rim and wall disagree".into());
        }
    }
    if c.x.abs() + r + 2. * t >= h.x || c.z.abs() + r + 2. * t >= h.z {
        return Err("opening too close to edge".into());
    }
    let background = if exit.is_some() {
        [
            passage(obs, h.y, c, r, t, 1.)?,
            passage(obs, h.y, c, r, t, -1.)?,
        ]
    } else {
        [0; 2]
    };
    Ok(Opening {
        offset_xz_m: [c.x, c.z],
        radius_m: r,
        depth_m: depth,
        kind: if exit.is_some() {
            Bore::Through
        } else {
            Bore::Blind
        },
        entry_side: rim.side as i8,
        entry_edges: rim.edges,
        exit_edges: exit.map_or(0, |e| e.edges),
        wall_points: wall.len(),
        floor_points,
        background_rays: background,
    })
}
pub(super) fn openings(obs: &[Ray], h: V, t: f64, link: f64) -> Result<Vec<Opening>> {
    let top = rims(obs, h, t, link, 1.)?;
    let mut bottom = rims(obs, h, t, link, -1.)?;
    let mut cuts = Vec::new();
    for r in top {
        let opposite = bottom
            .iter()
            .position(|b| radial(b.center - r.center) < link)
            .map(|i| bottom.remove(i));
        cuts.push(cut(obs, &r, opposite.as_ref(), h, t, link)?)
    }
    for r in bottom {
        cuts.push(cut(obs, &r, None, h, t, link)?)
    }
    if cuts.is_empty() || cuts.len() > 12 {
        return Err("need 1..12 observed openings".into());
    }
    cuts.sort_by(|a, b| order(&a.center(), &b.center()));
    for (i, p) in cuts.iter().enumerate() {
        for q in &cuts[..i] {
            if radial(p.center() - q.center()) < p.radius_m + q.radius_m + 2. * t {
                return Err("overlapping or unresolved cuts".into());
            }
        }
    }
    Ok(cuts)
}
