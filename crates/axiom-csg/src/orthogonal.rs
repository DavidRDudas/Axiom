//! Small rectilinear arrangements. The coordinate planes are the input
//! planes themselves. There is no resolution parameter or voxel rounding.
use super::*;
use axiom_geometry::Bounds;

struct Face<'a> {
    bounds: Bounds,
    label: &'a FaceLabel,
    index: usize,
}
fn planes(m: &Mesh) -> Option<[Vec<Face<'_>>; 3]> {
    if m.inspect().components != 1 {
        return None;
    }
    let mut planes = [vec![], vec![], vec![]];
    for (f, label) in m.labels()?.iter().enumerate() {
        let bounds = Bounds::of(&m.triangle_points(f))?;
        let k = (0..3).find(|&k| bounds.min[k] == bounds.max[k])?;
        planes[k].push(Face {
            bounds,
            label,
            index: f,
        });
    }
    Some(planes)
}

// For paired X-normal panels, compute a whole column with a single
// parity sweep. Midpoints lie strictly between all Y and Z planes, so
// even a ray on the internal diagonal crosses the rectangle exactly once.
fn columns(mesh: &Mesh, faces: &[Face<'_>], axes: &[Vec<f64>; 3]) -> Option<Vec<bool>> {
    let [nx, ny, nz] = axes.each_ref().map(Vec::len);
    let mut inside = vec![false; nx * ny * nz];
    let (pairs, tail) = faces.as_chunks::<2>();
    if !tail.is_empty() {
        return None;
    }
    for [a, b] in pairs {
        let Bounds { min, max } = a.bounds;
        if min != b.bounds.min || max != b.bounds.max {
            return None;
        }
        // Match opposite halves of either diagonal. The two missing
        // corners must themselves be opposite.
        let missing = |f: &Face<'_>| {
            let mut mask = 15u8;
            for p in mesh.triangle_points(f.index) {
                if ![min.y, max.y].contains(&p.y) || ![min.z, max.z].contains(&p.z) {
                    return None;
                }
                let corner = u8::from(p.y == max.y) + 2 * u8::from(p.z == max.z);
                mask &= !(1 << corner);
            }
            (mask.count_ones() == 1).then_some(mask.trailing_zeros())
        };
        if missing(a)? ^ missing(b)? != 3 {
            return None;
        }
        let lookup = |k: usize, x: f64| axes[k].iter().position(|&v| v == x);
        let x = lookup(0, min.x)?;
        let ys = lookup(1, min.y)?..lookup(1, max.y)?;
        for z in lookup(2, min.z)?..lookup(2, max.z)? {
            for y in ys.clone() {
                inside[(z * ny + y) * nx + x] ^= true;
            }
        }
    }
    for row in inside.chunks_exact_mut(nx) {
        for x in 1..nx {
            row[x] ^= row[x - 1];
        }
        if row[nx - 1] {
            return None;
        }
    }
    Some(inside)
}

// Conservative source witnesses for this rectangle. A bounding rectangle
// may include an extra triangle. Ambiguous material/source returns to CSG.
fn provenance(
    faces: &[Face<'_>],
    p: Point,
    q: Point,
    k: usize,
    scratch: &mut Vec<u32>,
) -> Option<FaceLabel> {
    let (i, j) = ((k + 1) % 3, (k + 2) % 3);
    let mut tags = faces
        .iter()
        .filter(|face| {
            let b = face.bounds;
            b.min[k] == p[k]
                && b.min[i] < q[i]
                && b.max[i] > p[i]
                && b.min[j] < q[j]
                && b.max[j] > p[j]
        })
        .map(|face| face.label);
    let mut tag = tags.next()?.clone();
    for t in tags {
        if t.source != tag.source || t.material != tag.material {
            return None;
        }
        tag = attributed(&tag, [t], scratch);
    }
    Some(tag)
}

pub(super) fn arrange(a: &Mesh, b: &Mesh, op: Operation) -> Option<Mesh> {
    // Avoid fragmentation on long sequences. Leave local pockets and
    // enclosed voids with the general incremental algorithm.
    if a.triangles().len() + b.triangles().len() > 256 {
        return None;
    }
    let (p, q) = (a.bounds()?, b.bounds()?);
    if op == Operation::Difference && !(0..3).any(|k| q.min[k] < p.min[k] && q.max[k] > p.max[k]) {
        return None;
    }
    let tags = [planes(a)?, planes(b)?];
    let mut axes = [vec![], vec![], vec![]];
    for point in a.positions().iter().chain(b.positions()) {
        for k in 0..3 {
            let x = point[k];
            if x != 0. && x.abs() < 1e-60 {
                return None;
            }
            axes[k].push(x);
        }
    }
    for axis in &mut axes {
        axis.sort_unstable_by(f64::total_cmp);
        axis.dedup();
        if axis.len() < 2 {
            return None;
        }
        for e in axis.windows(2) {
            let mid = (e[0] + e[1]) * 0.5;
            if !(e[0] < mid && mid < e[1]) {
                return None;
            }
        }
    }
    let dims = axes.each_ref().map(Vec::len);
    let size = dims.iter().product::<usize>();
    if size > 512 {
        return None;
    }
    let index = |[i, j, k]: [usize; 3]| (k * dims[1] + j) * dims[0] + i;
    let point = |c: [usize; 3]| Point::from_array([0, 1, 2].map(|k| axes[k][c[k]]));
    let mut inside = vec![[false; 2]; size];
    let left = columns(a, &tags[0][0], &axes);
    let right = columns(b, &tags[1][0], &axes);
    let mut cells = vec![];
    let filled = |[x, y]: [bool; 2]| match op {
        Operation::Union => x || y,
        Operation::Difference => x && !y,
        Operation::Intersection => x && y,
    };
    for z in 0..dims[2] - 1 {
        for y in 0..dims[1] - 1 {
            for x in 0..dims[0] - 1 {
                let c = [x, y, z];
                let m = (point(c) + point(c.map(|i| i + 1))) * 0.5;
                let idx = index(c);
                let state = [
                    left.as_ref()
                        .map_or_else(|| p.contains(m) && a.contains_off_surface(m), |v| v[idx]),
                    right
                        .as_ref()
                        .map_or_else(|| q.contains(m) && b.contains_off_surface(m), |v| v[idx]),
                ];
                inside[idx] = state;
                if filled(state) {
                    cells.push(c);
                }
            }
        }
    }
    let mut ids = vec![u32::MAX; size];
    let mut positions = vec![];
    let mut faces = vec![];
    let mut labels = vec![];
    let mut scratch = Vec::new();
    for c in cells {
        let here = inside[index(c)];
        for k in 0..3 {
            for high in [false, true] {
                let mut next = c;
                let other = if high {
                    next[k] += 1;
                    inside[index(next)]
                } else if c[k] == 0 {
                    [false; 2]
                } else {
                    next[k] -= 1;
                    inside[index(next)]
                };
                if filled(other) {
                    continue;
                }
                let mut v = c;
                v[k] += usize::from(high);
                let mut opposite = v;
                opposite[(k + 1) % 3] += 1;
                opposite[(k + 2) % 3] += 1;
                let tag = |s: usize, scratch: &mut Vec<u32>| {
                    provenance(&tags[s][k], point(v), point(opposite), k, scratch)
                };
                let owner = usize::from(here[0] == other[0]);
                let label = tag(owner, &mut scratch)?;
                if here[0] != other[0]
                    && here[1] != other[1]
                    && tag(1, &mut scratch)?.material != label.material
                {
                    return None;
                }
                let [a, b, c, d] = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(x, y)| {
                    let mut u = v;
                    u[(k + 1) % 3] += x;
                    u[(k + 2) % 3] += y;
                    let id = &mut ids[index(u)];
                    if *id == u32::MAX {
                        *id = positions.len() as u32;
                        positions.push(point(u));
                    }
                    *id
                });
                faces.extend(if high {
                    [[a, b, c], [a, c, d]]
                } else {
                    [[a, c, b], [a, d, c]]
                });
                labels.extend([label.clone(), label]);
            }
        }
    }
    if faces.is_empty() {
        return None;
    }
    let out = Mesh::new(positions, faces).ok()?.with_labels(labels).ok()?;
    if !out.inspect().passes_basic_checks || out.inspect().components != 1 {
        return None;
    }
    out.check_intersections().ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn column_parity_matches_per_cell_rays_and_rejects_incomplete_panels() {
        let stock = axiom_geometry::cuboid(Point::splat(4.))
            .unwrap()
            .labeled("stock");
        let cut = axiom_geometry::cuboid(Point::new(2., 2., 6.))
            .unwrap()
            .labeled("tool");
        let tunnel = arrange(&stock, &cut, Operation::Difference).unwrap();
        let axis = vec![-3., -2., -1., 0., 1., 2., 3.];
        let axes = [axis.clone(), axis.clone(), axis];
        for m in [&stock, &cut, &tunnel] {
            let mut panels = planes(m).unwrap();
            let fill = columns(m, &panels[0], &axes).unwrap();
            for x in 0..6 {
                for y in 0..6 {
                    for z in 0..6 {
                        let p = Point::new(x as f64 - 2.5, y as f64 - 2.5, z as f64 - 2.5);
                        assert_eq!(fill[(z * 7 + y) * 7 + x], m.contains_off_surface(p));
                    }
                }
            }
            panels[0].swap(0, 2);
            assert!(columns(m, &panels[0], &axes).is_none());
            panels[0].pop();
            assert!(columns(m, &panels[0], &axes).is_none());
        }
    }
}
