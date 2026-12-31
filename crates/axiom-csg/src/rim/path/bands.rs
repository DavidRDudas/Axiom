//! Multi-row fillets on paired strips of triangles. All adjacency is recovered
//! from the actual input. No primitive, axis or particular index order is assumed.
use super::*;
mod patch;
use patch::Patch;

const RUNOUT: &str = "fillet runs past a support, reaches a sharp boundary or exceeds 32 rows";
const SKEW: &str = "curved supports need aligned section profiles without twists or reversals";
const SOLVE: &str = "no regular tangent circle on the two curved supports at this radius";
const LIMIT: &str = "multi-row fillet exceeds the support or section budget";
const MAX_ROWS: usize = 32;
const BAND_ARC: usize = 66;

struct Band {
    // One transverse column per original crease vertex. A plane has no rows.
    rows: Vec<Vec<u32>>,
    strips: Vec<Vec<usize>>,
    patch: Option<Patch>,
}

fn other(s: &Surface<'_>, face: usize, a: u32, b: u32) -> u32 {
    *s.mesh.triangles()[face]
        .iter()
        .find(|&&v| v != a && v != b)
        .unwrap()
}

// Try each diagonal convention. Require a complete strip with consistent
// shared columns and pick the more transverse of the valid continuations.
fn layer(
    s: &Surface<'_>,
    path: &Spine,
    band: &Band,
    k: usize,
    diagonal: bool,
    seen: &BTreeSet<u32>,
) -> Option<(Vec<u32>, Vec<usize>, f64)> {
    let last = band.rows.last()?;
    let mut next = vec![];
    let mut faces = vec![];
    let mut cost = 0.;
    for i in 0..path.segments.len() {
        let j = (i + 1) % last.len();
        let (a, b) = (last[i], last[j]);
        let order = |x, y| if k == 0 { [x, y] } else { [y, x] };
        if !band.strips.is_empty() && s.sharp([a, b]).is_some() {
            return None;
        }
        let first = s.faces[&order(a, b)];
        let third = other(s, first, a, b);
        let pivot = if diagonal { a } else { b };
        let across = if diagonal {
            order(a, third)
        } else {
            order(third, b)
        };
        if s.sharp(across).is_some() {
            return None;
        }
        let second = s.faces[&across];
        let far = other(s, second, third, pivot);
        let (u, v) = if diagonal { (far, third) } else { (third, far) };
        if seen.contains(&u) || seen.contains(&v) || u == v || s.axis(a, b).dot(s.axis(u, v)) < 0.8
        {
            return None;
        }
        if i == 0 {
            next.push(u);
        }
        if next[i] != u {
            return None;
        }
        next.push(v);
        faces.extend([first, second]);
        let along = s.axis(a, b);
        for (idx, p, q) in [(i, a, u), (j, b, v)] {
            let col = s.axis(p, q);
            let skew = col.dot(along);
            if skew.abs() > 0.75 {
                return None;
            }
            cost += skew * skew;
            if band.rows.len() > 1 {
                let prev = band.rows[band.rows.len() - 2][idx];
                if s.axis(prev, p).dot(col) < SHARP {
                    return None;
                }
            }
            if !path.closed && (idx == 0 || idx + 1 == last.len()) {
                let cap = if idx == 0 { 2 } else { 3 };
                let normal = s.normals[path.planes[cap]?];
                if (s.pt(q) - s.pt(path.nodes[idx])).dot(normal).abs() > EPS {
                    return None;
                }
                if ![s.faces[&[p, q]], s.faces[&[q, p]]]
                    .iter()
                    .any(|&f| path.side[f] == Some(cap))
                {
                    return None;
                }
            } else if s.sharp([p, q]).is_some() {
                return None;
            }
        }
    }
    if path.closed && next.pop()? != next[0] {
        return None;
    }
    if next.iter().collect::<BTreeSet<_>>().len() != last.len() {
        return None;
    }
    Some((next, faces, cost))
}

impl Band {
    fn span_count(&self) -> usize {
        self.patch
            .as_ref()
            .map_or(self.strips.len(), |p| p.profiles[0].len() - 1)
    }
    fn walk(s: &Surface<'_>, path: &Spine, k: usize) -> Self {
        let mut band = Self {
            rows: vec![path.nodes.clone()],
            strips: vec![],
            patch: None,
        };
        if path.planes[k].is_some() {
            return band;
        }
        let mut seen: BTreeSet<_> = path.nodes.iter().copied().collect();
        for _ in 0..MAX_ROWS {
            let candidate = [false, true]
                .into_iter()
                .filter_map(|d| layer(s, path, &band, k, d, &seen))
                .min_by(|a, b| a.2.total_cmp(&b.2));
            let Some((row, faces, _)) = candidate else {
                break;
            };
            seen.extend(&row);
            band.rows.push(row);
            band.strips.push(faces);
        }
        band
    }
}

// Piecewise cubic Hermite interpolation parameterized by chord distance.
// Derivatives at a shared knot are identical on both spans.
struct Profile {
    p: Vec<Point>,
    knots: Vec<f64>,
    d: Vec<Point>,
}
struct Jet {
    p: Point,
    v: Point,
    a: Point,
}
impl Profile {
    fn new(p: Vec<Point>) -> Result<Self> {
        let mut knots = vec![0.];
        let mut dirs = vec![];
        for pair in p.windows(2) {
            let delta = pair[1] - pair[0];
            if delta.length() < EPS {
                return Err(SKEW.into());
            }
            knots.push(knots.last().unwrap() + delta.length());
            dirs.push(delta.normalize());
        }
        let mut d = vec![dirs[0]];
        for i in 1..dirs.len() {
            if dirs[i - 1].dot(dirs[i]) < SHARP {
                return Err(SKEW.into());
            }
            let u = (knots[i] - knots[i - 1]) / (knots[i + 1] - knots[i - 1]);
            d.push(dirs[i - 1].lerp(dirs[i], u).normalize());
        }
        d.push(*dirs.last().unwrap());
        let n = d.len() - 1;
        if n > 1 {
            d[0] = (2. * dirs[0] - d[1]).normalize();
            d[n] = (2. * dirs[n - 1] - d[n - 1]).normalize();
        }
        Ok(Self { p, knots, d })
    }
    fn length(&self) -> f64 {
        *self.knots.last().unwrap()
    }
    fn at(&self, t: f64) -> Jet {
        let i = self
            .knots
            .partition_point(|&x| x <= t)
            .min(self.knots.len() - 1)
            - 1;
        let h = self.knots[i + 1] - self.knots[i];
        let u = (t - self.knots[i]) / h;
        let v = (self.p[i + 1] - self.p[i]) / h;
        let a = 3. * v - 2. * self.d[i] - self.d[i + 1];
        let b = self.d[i] + self.d[i + 1] - 2. * v;
        Jet {
            p: self.p[i] + (h * u) * (self.d[i] + u * (a + u * b)),
            v: self.d[i] + u * (2. * a + 3. * u * b),
            a: (2. * a + 6. * u * b) / h,
        }
    }
    fn offset(&self, t: f64, n: Point, r: f64) -> (Point, Point) {
        let j = self.at(t);
        let unit = j.v.normalize();
        let derivative = (j.a - unit * j.a.dot(unit)) / j.v.length();
        (j.p + r * n.cross(unit), j.v + r * n.cross(derivative))
    }
}

struct Contact {
    curves: [Profile; 2],
    travel: [f64; 2],
    center: Point,
    radius: f64,
}
impl Contact {
    fn solve(curves: [Profile; 2], r: f64) -> Result<Self> {
        let [a, b] = curves.each_ref().map(|p| p.d[0]);
        let n = a.cross(b).try_normalize().ok_or(SKEW)?;
        let dot = a.dot(b);
        if dot.abs() > 0.97 {
            return Err(SKEW.into());
        }
        for curve in &curves {
            if curve.p.iter().any(|&p| (p - curve.p[0]).dot(n).abs() > EPS) {
                return Err(SKEW.into());
            }
        }
        let initial = r * ((1. + dot) / (1. - dot)).sqrt();
        let mut t = curves.each_ref().map(|p| initial.min(p.length()));
        // Newton step for equality of the two inward offsets. A bounded
        // backtrack keeps both contacts on their own connected supports.
        for _ in 0..24 {
            let (x, u) = curves[0].offset(t[0], n, r);
            let (y, v) = curves[1].offset(t[1], -n, r);
            let gap = y - x;
            let det = u.cross(v).dot(n);
            if det < 1e-5 || u.dot(curves[0].at(t[0]).v) <= 0. || v.dot(curves[1].at(t[1]).v) <= 0.
            {
                return Err(SOLVE.into());
            }
            if gap.length() < 1e-12 {
                if (0..2).any(|k| t[k] < EPS || curves[k].length() - t[k] < EPS) {
                    return Err(RUNOUT.into());
                }
                return Ok(Self {
                    curves,
                    travel: t,
                    center: (x + y) * 0.5,
                    radius: r,
                });
            }
            let delta = [gap.cross(v).dot(n) / det, gap.cross(u).dot(n) / det];
            let mut step = 1.;
            let mut improved = false;
            for _ in 0..12 {
                let q =
                    std::array::from_fn(|k| (t[k] + step * delta[k]).clamp(0., curves[k].length()));
                if curves[0]
                    .offset(q[0], n, r)
                    .0
                    .distance(curves[1].offset(q[1], -n, r).0)
                    < gap.length()
                {
                    t = q;
                    improved = true;
                    break;
                }
                step *= 0.5;
            }
            if !improved {
                return Err(RUNOUT.into());
            }
        }
        Err(SOLVE.into())
    }
    fn arc(&self, out: &mut Skin) -> Result<Vec<u32>> {
        let [p, q] = std::array::from_fn(|k| self.curves[k].at(self.travel[k]).p);
        let x = (p - self.center).normalize();
        let y = (q - self.center).normalize();
        let theta = x.dot(y).clamp(-1., 1.).acos();
        if theta.sin() < 1e-5 {
            return Err(SOLVE.into());
        }
        let axis = (y - x * x.dot(y)).normalize();
        let mut points = vec![out.vertex(p)];
        for j in 1..BAND_ARC {
            // Short first and last chords reduce the contact normal jump.
            let t = theta * (j as f64 - 0.875) / (BAND_ARC as f64 - 1.75);
            points.push(out.vertex(self.center + self.radius * (x * t.cos() + axis * t.sin())));
        }
        points.push(out.vertex(q));
        Ok(points)
    }
}

// Interpolate all columns at the same longitudinal station. Retain the
// original vertices on the outer boundary of the rebuilt band.
fn interp(path: &Spine, s: &Surface<'_>, i: usize, t: f64, p: impl Fn(usize) -> Point) -> Point {
    let n = path.nodes.len();
    if t == 0. {
        return p(i);
    }
    let j = (i + 1) % n;
    let (a, b) = (p(i), p(j));
    let before = if !path.closed && i == 0 {
        2. * a - b
    } else {
        p((i + n - 1) % n)
    };
    let after = if !path.closed && j + 1 == n {
        2. * b - a
    } else {
        p((j + 1) % n)
    };
    // All points on a rib must use the *same* weights. Computing knot
    // distances on each offset row independently can twist a planar section.
    let chord = |k: usize| s.pt(path.nodes[k]).distance(s.pt(path.nodes[(k + 1) % n]));
    let h = chord(i);
    let prev = if i == 0 && !path.closed {
        h
    } else {
        chord((i + n - 1) % n)
    };
    let next = if j + 1 == n && !path.closed {
        h
    } else {
        chord(j)
    };
    // Quadratic one-sided derivatives avoid flattening the first and
    // last span of a helix. Interior derivatives share the same knots.
    let u = if !path.closed && i == 0 {
        (b - a) + h / (h + next) * ((b - a) - (after - b) * (h / next))
    } else {
        (b - before) * (h / (h + prev))
    };
    let v = if !path.closed && j + 1 == n {
        (b - a) + h / (h + prev) * ((b - a) - (a - before) * (h / prev))
    } else {
        (after - a) * (h / (h + next))
    };
    a.lerp(b, t * t * (3. - 2. * t)) + t * (1. - t) * ((1. - t) * u - t * v)
}

struct Stations {
    cuts: Vec<Contact>,
    starts: Vec<usize>,
    fractions: Vec<f64>,
    depth: [usize; 2],
}
impl Stations {
    fn sample(s: &Surface<'_>, path: &Spine, bands: &[Band; 2], law: [f64; 3]) -> Result<Self> {
        let mut length = vec![0.];
        for &[a, b] in &path.segments {
            length.push(length.last().unwrap() + s.pt(a).distance(s.pt(b)));
        }
        let total = *length.last().unwrap();
        let intervals = steps(law[0], law[1])?.max(steps(law[1], law[2])?);
        let planar = path.planes[0].is_some() || path.planes[1].is_some();
        let directions = if planar {
            (0..path.nodes.len())
                .map(|i| path.directions(s, i))
                .collect::<Result<Vec<_>>>()?
        } else {
            vec![]
        };
        let mut cuts = vec![];
        let mut starts = vec![];
        let mut local = vec![];
        let mut depth = [0; 2];
        for i in 0..path.nodes.len() {
            starts.push(cuts.len());
            let lo = length[i] / total;
            let mut fractions = vec![0.];
            let mut span = 0.;
            if let Some(&[a, b]) = path.segments.get(i) {
                span = (length[i + 1] - length[i]) / total;
                let mut angle = 0_f64;
                if i > 0 || path.closed {
                    let j = (i + path.nodes.len() - 1) % path.nodes.len();
                    angle = angle.max(s.axis(path.nodes[j], a).angle_between(s.axis(a, b)));
                }
                if i + 1 < path.segments.len() || path.closed {
                    angle = angle.max(
                        s.axis(a, b)
                            .angle_between(s.axis(b, path.nodes[(i + 2) % path.nodes.len()])),
                    );
                }
                // Even a straight crease may carry a rotating section.
                let mut twist = 0.0_f64;
                for band in bands {
                    if band.span_count() == 0 {
                        continue;
                    }
                    let direction = |j: usize| {
                        let p = if let Some(patch) = &band.patch {
                            patch.profiles[j][1]
                        } else {
                            s.pt(band.rows[1][j])
                        };
                        (p - s.pt(path.nodes[j])).normalize()
                    };
                    let u = direction(i);
                    let v = direction((i + 1) % path.nodes.len());
                    angle = angle.max(u.angle_between(v));
                    twist = twist.max(s.axis(a, b).dot(u.cross(v)).abs().atan2(u.dot(v)));
                }
                let density = if bands.iter().any(|b| b.patch.is_some()) {
                    4.
                } else {
                    2.
                };
                let count = (density * intervals as f64 * span - 1e-10)
                    .max(angle / 0.75_f64.to_radians() - 1e-8)
                    .max(twist / 0.30_f64.to_radians() - 1e-8)
                    .ceil() as usize;
                fractions.extend((1..count).map(|j| j as f64 / count as f64));
                let mid = (0.5 - lo) / span;
                if mid > 1e-6 && mid < 1. - 1e-6 && fractions.iter().all(|v| (mid - v).abs() > 1e-6)
                {
                    fractions.push(mid);
                    fractions.sort_by(f64::total_cmp);
                }
            }
            if cuts.len() + fractions.len() > MAX_STATIONS {
                return Err(LIMIT.into());
            }
            for t in fractions {
                let f = 2. * (lo + span * t);
                let r = if f <= 1. {
                    smooth(law[0], law[1], f)
                } else {
                    smooth(law[1], law[2], f - 1.)
                };
                let curve = |k: usize| -> Result<Profile> {
                    let band = &bands[k];
                    if let Some(patch) = &band.patch {
                        return patch.profile(s, path, i, t);
                    }
                    let mut profile: Vec<_> = band
                        .rows
                        .iter()
                        .map(|row| interp(path, s, i, t, |j| s.pt(row[j])))
                        .collect();
                    if path.planes[k].is_some() {
                        let dir = interp(path, s, i, t, |j| directions[j][k])
                            .try_normalize()
                            .ok_or(SKEW)?;
                        profile.push(profile[0] + dir * (32. * r));
                    }
                    Profile::new(profile)
                };
                let cut = Contact::solve([curve(0)?, curve(1)?], r).map_err(|e| {
                    format!(
                        "{e} at section {} ({} and {} rows)",
                        cuts.len() + 1,
                        bands[0].span_count(),
                        bands[1].span_count()
                    )
                })?;
                for (k, d) in depth.iter_mut().enumerate() {
                    if path.planes[k].is_none() {
                        let knots = &cut.curves[k].knots;
                        let m = knots.partition_point(|x| *x < cut.travel[k] + EPS);
                        // Allow up to four spans to ease back onto the
                        // original outer chords without a narrow ridge.
                        *d = if bands[k].patch.is_some() {
                            knots.len() - 1
                        } else {
                            (*d).max((m + 4).min(knots.len() - 1))
                        };
                    }
                }
                cuts.push(cut);
                local.push(t);
            }
        }
        if cuts.len() * (BAND_ARC + 1 + 2 * (depth[0] + depth[1])) > 250_000 {
            return Err(LIMIT.into());
        }
        Ok(Self {
            cuts,
            starts,
            fractions: local,
            depth,
        })
    }
    fn range(&self, i: usize) -> std::ops::Range<usize> {
        self.starts[i]..self.starts.get(i + 1).copied().unwrap_or(self.cuts.len())
    }
}

struct Rib {
    arc: Vec<u32>,
    // Each side runs from its contact to just short of the retained boundary.
    sides: [Vec<u32>; 2],
}
fn flank_fraction(j: usize, steps: usize) -> f64 {
    if j == 1 && steps > 2 {
        0.125 / steps as f64
    } else {
        j as f64 / steps as f64
    }
}
impl Rib {
    fn new(out: &mut Skin, cut: &Contact, depth: [usize; 2]) -> Result<Self> {
        let arc = cut.arc(out)?;
        let sides = std::array::from_fn(|k| {
            let mut ids = vec![arc[k * BAND_ARC]];
            let curve = &cut.curves[k];
            let span = curve.knots[depth[k]] - cut.travel[k];
            let steps = depth[k] * 2;
            for j in 1..steps {
                // Concentrate samples near contact where the tangent matters most.
                let t = flank_fraction(j, steps);
                ids.push(out.vertex(curve.at(cut.travel[k] + span * (0.5 * t * (1. + t))).p));
            }
            ids
        });
        Ok(Self { arc, sides })
    }
    fn end(&self, outer: [Option<u32>; 2]) -> Vec<u32> {
        outer[0]
            .into_iter()
            .chain(self.sides[0].iter().skip(1).rev().copied())
            .chain(self.arc.iter().copied())
            .chain(self.sides[1].iter().skip(1).copied())
            .chain(outer[1])
            .collect()
    }
}

fn join(
    out: &mut Skin,
    s: &Surface<'_>,
    path: &Spine,
    bands: &[Band; 2],
    stations: &Stations,
    ribs: &[Rib],
) -> Result<()> {
    let labels = s.mesh.labels().unwrap();
    let mut removed = vec![false; s.normals.len()];
    for (k, band) in bands.iter().enumerate() {
        if let Some(patch) = &band.patch {
            for &face in &patch.faces {
                if std::mem::replace(&mut removed[face], true) {
                    return Err(OVERLAP.into());
                }
            }
            continue;
        }
        for layer in &band.strips[..stations.depth[k]] {
            for (j, &face) in layer.iter().enumerate() {
                let [a, b] = path.segments[j / 2];
                let src = s.faces[&if k == 0 { [a, b] } else { [b, a] }];
                if removed[face]
                    || labels[face].material != labels[src].material
                    || path.side[face].is_some_and(|v| v != k)
                {
                    return Err("overlapping or mixed-material surface bands".into());
                }
                removed[face] = true;
            }
        }
    }
    let mut planes: [Vec<Edge>; 4] = std::array::from_fn(|_| vec![]);
    for (i, &[a, b]) in path.segments.iter().enumerate() {
        for j in stations.range(i) {
            // The untouched boundary is a chord. Ease out the difference
            // between its cubic and linear positions before reaching it.
            // Otherwise the last narrow row absorbs the entire sagitta.
            let t = stations.fractions[j];
            if t > 0. {
                for (k, band) in bands.iter().enumerate() {
                    let d = stations.depth[k];
                    if d == 0 {
                        continue;
                    }
                    let chord = if let Some(patch) = &band.patch {
                        patch.boundary_point(s, i, t)
                    } else {
                        let row = &band.rows[d];
                        s.pt(row[i]).lerp(s.pt(row[(i + 1) % row.len()]), t)
                    };
                    let offset = chord - stations.cuts[j].curves[k].p[d];
                    let side = &ribs[j].sides[k];
                    for (idx, &id) in side.iter().enumerate().skip(1) {
                        let f = flank_fraction(idx, side.len());
                        let w = (f * (1. + f) - 1.).max(0.);
                        out.points[id as usize] += offset * smooth(0., 1., w);
                    }
                }
            }
            let (p, q) = (&ribs[j], &ribs[(j + 1) % ribs.len()]);
            out.strip(&p.arc, &q.arc, &labels[s.faces[&[a, b]]]);
            for k in 0..2 {
                let (left, right) = (&p.sides[k], &q.sides[k]);
                if path.planes[k].is_some() {
                    planes[k].push(if k == 0 {
                        [left[0], right[0]]
                    } else {
                        [right[0], left[0]]
                    });
                } else if k == 0 {
                    out.strip(right, left, &labels[s.faces[&[a, b]]]);
                } else {
                    out.strip(left, right, &labels[s.faces[&[b, a]]]);
                }
            }
        }
        for (k, band) in bands.iter().enumerate() {
            if stations.depth[k] == 0 || band.patch.is_some() {
                continue;
            }
            let row = &band.rows[stations.depth[k]];
            let (u, v) = (row[i], row[(i + 1) % row.len()]);
            let tag = &labels[s.faces[&if k == 0 { [a, b] } else { [b, a] }]];
            let outer = |j: usize| *ribs[j % ribs.len()].sides[k].last().unwrap();
            let range = stations.range(i);
            let mid = (range.start + range.end) / 2;
            let mut triangle = |x, y, z| out.face(if k == 0 { [x, y, z] } else { [y, x, z] }, tag);
            for j in range {
                triangle(outer(j), outer(j + 1), if j < mid { u } else { v });
            }
            triangle(outer(mid), v, u);
        }
    }
    for (k, band) in bands.iter().enumerate() {
        if let Some(patch) = &band.patch {
            patch.bridge(out, s, path, k, stations, ribs);
        }
    }
    // Trim end faces and any planar flank with the same indices. In
    // particular, all previous column vertices inside an end cut disappear.
    for (f, &tri) in s.mesh.triangles().iter().enumerate() {
        if removed[f] {
            continue;
        }
        let Some(k) = path.side[f].filter(|&k| path.planes[k].is_some()) else {
            out.face(tri, &labels[f]);
            continue;
        };
        for [a, b] in edges(tri) {
            let neighbor = s.faces[&[b, a]];
            if path.side[neighbor] == Some(k) || removed[neighbor] {
                continue;
            }
            let parent = if k < 2 {
                k
            } else {
                path.side[neighbor].unwrap_or(k)
            };
            let replace = |v: u32| -> Result<u32> {
                match path.index.get(&v) {
                    None => Ok(v),
                    Some(&i) if parent < 2 => Ok(ribs[stations.starts[i]].arc[parent * BAND_ARC]),
                    _ => Err(ENDS.into()),
                }
            };
            planes[k].push([replace(a)?, replace(b)?]);
        }
    }
    if !path.closed {
        for (id, k) in [(0, 2), (path.nodes.len() - 1, 3)] {
            let ends = std::array::from_fn(|j| {
                (stations.depth[j] != 0).then(|| {
                    if let Some(patch) = &bands[j].patch {
                        patch.end(id == 0)
                    } else {
                        bands[j].rows[stations.depth[j]][id]
                    }
                })
            });
            let mut ids = ribs[stations.starts[id]].end(ends);
            if k == 2 {
                ids.reverse();
            }
            planes[k].extend(chain(&ids));
        }
    }
    for (k, edges) in planes.iter().enumerate() {
        if let Some(f) = path.planes[k] {
            let n = s.normals[f];
            let u = n.any_orthonormal_vector();
            out.patch(
                edges,
                s.pt(s.mesh.triangles()[f][0]),
                u,
                n.cross(u),
                &labels[f],
            )?;
        }
    }
    Ok(())
}

pub(super) fn build(s: &Surface<'_>, path: &Spine, law: [f64; 3]) -> Result<Skin> {
    let mut bands = std::array::from_fn(|k| Band::walk(s, path, k));
    let result = if bands.iter().all(|b| b.strips.len() < 2)
        || (0..2).any(|k| path.planes[k].is_none() && bands[k].strips.is_empty())
    {
        Err(FOLD.into())
    } else {
        Stations::sample(s, path, &bands, law)
    };
    let stations = match result {
        Ok(stations) => stations,
        Err(first) if first == LIMIT || bands.iter().any(|b| b.strips.len() == MAX_ROWS) => {
            return Err(first);
        }
        Err(first) => {
            patch::recover(s, path, &mut bands).map_err(|e| format!("{first}. {e}"))?;
            Stations::sample(s, path, &bands, law)?
        }
    };
    let mut out = Skin {
        points: s.mesh.positions().to_vec(),
        ..Skin::default()
    };
    let ribs = stations
        .cuts
        .iter()
        .map(|c| Rib::new(&mut out, c, stations.depth))
        .collect::<Result<Vec<_>>>()?;
    join(&mut out, s, path, &bands, &stations, &ribs)?;
    Ok(out)
}
