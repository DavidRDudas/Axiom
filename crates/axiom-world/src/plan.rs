//! Occupancy, grade-constrained network and spaced planting.
use super::{
    Stream,
    grammar::{Kind, Lot},
    tile::*,
};
use serde::Serialize;
use std::{cmp::Reverse, collections::BinaryHeap};

#[derive(Debug, Serialize)]
pub struct Site {
    pub lot: String,
    pub kind: Kind,
    pub center: [f64; 3],
    pub door: Cell,
    pub route: Vec<Cell>,
}
#[derive(Debug, Serialize)]
pub struct Tree {
    pub at: [f64; 3],
    pub height: f64,
    pub species: u32,
}

#[derive(Serialize)]
pub struct Layout {
    pub sites: Vec<Site>,
    pub trees: Vec<Tree>,
    pub road_cells: usize,
    pub steepest: f64,
    pub regraded_vertices: usize,
    pub expanded: usize,
}

const ACCESS: Cell = (6, 0);
fn route(
    tile: &Tile,
    blocked: &[bool],
    start: Cell,
    expanded: &mut usize,
) -> Result<Vec<Cell>, String> {
    let mut open = BinaryHeap::new();
    let mut best = vec![u32::MAX; W * D];
    let mut prev = vec![usize::MAX; W * D];
    let h = |(x, z): Cell| ((x.abs_diff(ACCESS.0) + z) * 6) as u32;
    let traversable = |p: Cell| {
        p.0 >= 5 && !blocked[id(p)] && tile.slope(p) <= GRADE && tile.center(p) > WATER + 0.15
    };
    if !traversable(start) {
        return Err(format!("door at {start:?} is too steep or blocked"));
    }
    best[id(start)] = 0;
    open.push(Reverse((h(start), 0, start)));
    while let Some(Reverse((_, cost, p))) = open.pop() {
        if cost != best[id(p)] {
            continue;
        }
        *expanded += 1;
        if p == ACCESS {
            let mut path = Vec::new();
            let mut cell = id(p);
            while cell != usize::MAX {
                path.push((cell % W, cell / W));
                cell = prev[cell];
            }
            path.reverse();
            return Ok(path);
        }
        for (dx, dz) in [(0, -1), (-1, 0), (0, 1), (1, 0)] {
            let q = (p.0.wrapping_add_signed(dx), p.1.wrapping_add_signed(dz));
            if q.0 >= W || q.1 >= D || !traversable(q) {
                continue;
            }
            let slope = tile.slope(q);
            let step = if tile.slots[id(q)] == ROAD { 6 } else { 13 };
            let g = cost + step + (slope * slope * 145.).round() as u32;
            if g < best[id(q)] {
                best[id(q)] = g;
                prev[id(q)] = id(p);
                open.push(Reverse((g + h(q), g, q)));
            }
        }
    }
    Err(format!(
        "no dry route from {start:?} to bridge approach under grade limit {GRADE}"
    ))
}
pub(super) fn seed_for(root: &Stream, name: &str) -> Stream {
    name.bytes()
        .fold(root.child(903, 0), |s, b| s.child(904, b as usize))
}
/// Reserve the full footprint and locally grade the building pad.
fn prepare(tile: &mut Tile, lots: &[Lot], root: &Stream) -> Result<(Vec<Site>, Vec<bool>), String> {
    let mut blocked = vec![false; W * D];
    let mut sites = vec![];
    let mut pads: Vec<(usize, usize, f64)> = vec![];
    for lot in lots {
        if lot.kind == Kind::Green {
            continue;
        }
        let b = lot.bounds;
        if b.width < 10 || b.depth < 10 {
            return Err(format!("{} needs a plot at least 10 by 10 cells", lot.id));
        }
        let mut r = seed_for(root, &lot.id);
        let x = b.x + 5 + (r.next() % (b.width - 9) as u64) as usize;
        let z = b.z + 5 + (r.next() % (b.depth - 9) as u64) as usize;
        // Bound the height difference to earlier pads and the immutable seams.
        let mut top = tile
            .vertex(x, z)
            .min(2.11 + 0.22 * (z - 4).min(x - 9) as f64);
        for &(u, v, t) in &pads {
            let gap =
                (x.abs_diff(u).saturating_sub(8) + z.abs_diff(v).saturating_sub(8)) as f64 * 0.22;
            top = top.clamp(t - gap, t + gap);
        }
        pads.push((x, z, top));
        for i in x - 3..=x + 3 {
            for j in z - 3..=z + 3 {
                let y = &mut tile.h[j * (W + 1) + i];
                *y = top;
                if i < x + 3 && j < z + 3 {
                    blocked[id((i, j))] = true;
                }
            }
        }
        let door = (x, if tile.sign[1] > 0 { z + 3 } else { z - 4 });
        for i in x - 1..=x + 1 {
            for j in door.1..=door.1 + 1 {
                let y = &mut tile.h[j * (W + 1) + i];
                *y = top;
            }
        }
        let [wx, wz] = tile.world(x as f64, z as f64);
        sites.push(Site {
            lot: lot.id.clone(),
            kind: lot.kind,
            center: [wx, top + 0.06, wz],
            door,
            route: vec![],
        });
    }
    Ok((sites, blocked))
}
// Two sweeps compute min_j(h[j] + 0.22 * Manhattan(i,j)). The
// negated transform supplies the matching lower bound on fixed pads.
fn envelope(h: &mut [f64]) {
    for z in 0..=D {
        for x in 5..=W {
            let i = z * (W + 1) + x;
            if x > 5 {
                h[i] = h[i].min(h[i - 1] + 0.22);
            }
            if z > 0 {
                h[i] = h[i].min(h[i - W - 1] + 0.22);
            }
        }
    }
    for z in (0..=D).rev() {
        for x in (5..=W).rev() {
            let i = z * (W + 1) + x;
            if x < W {
                h[i] = h[i].min(h[i + 1] + 0.22);
            }
            if z < D {
                h[i] = h[i].min(h[i + W + 1] + 0.22);
            }
        }
    }
}
fn grade(tile: &mut Tile, sites: &[Site]) {
    let mut neg = vec![f64::INFINITY; tile.h.len()];
    for s in sites {
        let (x, z) = (s.center[0].abs() as usize, s.center[2].abs() as usize);
        for v in z - 3..=z + 3 {
            for u in x - 3..=x + 3 {
                let k = v * (W + 1) + u;
                neg[k] = -tile.h[k];
            }
        }
        for v in s.door.1..=s.door.1 + 1 {
            for u in x - 1..=x + 1 {
                let k = v * (W + 1) + u;
                neg[k] = -tile.h[k];
            }
        }
    }
    envelope(&mut neg);
    envelope(&mut tile.h);
    for (a, b) in tile.h.iter_mut().zip(neg) {
        *a = (a.max(-b) * 10000.).round() / 10000.;
    }
}
fn plant(tile: &Tile, blocked: &[bool], root: &Stream, count: usize) -> Result<Vec<Tree>, String> {
    let mut trees = Vec::<Tree>::new();
    for i in 0..count {
        let mut candidates = root.child(95, i);
        let mut form = root.child(96, i);
        let species = if form.next().is_multiple_of(5) { 1 } else { 0 };
        let height = form.uniform(2.7, 5.35);
        let radius = 0.24 * height;
        for _ in 0..2048 {
            let x = (candidates.uniform(5.1, W as f64 - 1.4) * 10000.).round() / 10000.;
            let z = (candidates.uniform(1.4, D as f64 - 1.4) * 10000.).round() / 10000.;
            let (a, b) = (x as usize, z as usize);
            if tile.slope((a, b)) > 0.78 {
                continue;
            }
            let [wx, wz] = tile.world(x, z);
            let clearance = |t: &Tree| (t.at[0] - wx).hypot(t.at[2] - wz);
            if trees
                .iter()
                .any(|t| clearance(t) < radius + t.height * 0.24 + 0.08)
            {
                continue;
            }
            let mut conflict = false;
            for u in a.saturating_sub(2)..=(a + 2).min(W - 1) {
                for v in b.saturating_sub(2)..=(b + 2).min(D - 1) {
                    let k = id((u, v));
                    if !blocked[k] && tile.slots[k] != ROAD {
                        continue;
                    }
                    let dx = (x - u as f64 - 0.5).abs() - 0.5;
                    let dz = (z - v as f64 - 0.5).abs() - 0.5;
                    if dx.max(0.).hypot(dz.max(0.)) < radius + 0.1 {
                        conflict = true;
                    }
                }
            }
            if conflict {
                continue;
            }
            trees.push(Tree {
                at: [wx, tile.sample(x, z), wz],
                height,
                species,
            });
            break;
        }
        if trees.len() <= i {
            return Err(format!(
                "no safe tree site {i} in 2048 attempts, reduce --trees"
            ));
        }
    }
    Ok(trees)
}
pub fn layout(
    tile: &mut Tile,
    lots: &[Lot],
    root: &Stream,
    count: usize,
) -> Result<Layout, String> {
    let (mut sites, blocked) = prepare(tile, lots, root)?;
    let mut expanded = 0;
    for x in 5..=6 {
        tile.slots[id((x, 0))] = ROAD;
    }
    let connect =
        |tile: &mut Tile, sites: &mut [Site], expanded: &mut usize| -> Result<(), String> {
            for house in sites {
                let path = route(tile, &blocked, house.door, expanded)?;
                for &p in &path {
                    tile.slots[id(p)] = ROAD;
                }
                house.route = path;
            }
            Ok(())
        };
    let slots = tile.slots.clone();
    let mut regraded_vertices = 0;
    if connect(tile, &mut sites, &mut expanded).is_err() {
        // Retry on a grade-constrained surface. Only change vertices touched by the new roads.
        tile.slots = slots;
        let old = tile.h.clone();
        grade(tile, &sites);
        connect(tile, &mut sites, &mut expanded)?;
        let mut used = vec![false; old.len()];
        for (i, &s) in tile.slots.iter().enumerate() {
            if s == ROAD {
                let k = i / W * (W + 1) + i % W;
                for d in [0, 1, W + 1, W + 2] {
                    used[k + d] = true;
                }
            }
        }
        for (i, y) in tile.h.iter_mut().enumerate() {
            if !used[i] {
                *y = old[i];
            } else if *y != old[i] {
                regraded_vertices += 1;
            }
        }
    }
    let mut road_cells = 0;
    let mut steepest = 0f64;
    for i in 0..W * D {
        if tile.slots[i] == ROAD {
            road_cells += 1;
            steepest = steepest.max(tile.slope((i % W, i / W)));
            if blocked[i] || steepest > GRADE {
                return Err("road crosses a blocked or steep cell".into());
            }
        }
    }
    let trees = plant(tile, &blocked, root, count)?;
    Ok(Layout {
        sites,
        trees,
        road_cells,
        steepest,
        regraded_vertices,
        expanded,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grammar::{Grammar, Rect};
    #[test]
    fn roads_and_planting() {
        let rules = Grammar::parse(include_str!("district.json")).unwrap();
        let mut retries = 0;
        for seed in 0..64 {
            for index in 0..4 {
                let root = Stream(seed).child(809, index);
                let lots = rules
                    .expand(
                        root.0,
                        Rect {
                            x: 7,
                            z: 0,
                            width: 25,
                            depth: 24,
                        },
                    )
                    .unwrap();
                let mut tile = Tile::new(seed, &root, index, [0, 5, 32][seed as usize % 3]);
                let before = tile.h.clone();
                let l = layout(&mut tile, &lots, &root, 32)
                    .unwrap_or_else(|e| panic!("{seed}:{index} {e}"));
                assert_eq!(l.trees.len(), 32);
                assert_eq!(tile.h[..=W], before[..=W]);
                for z in 0..=D {
                    assert_eq!(tile.vertex(0, z), before[z * (W + 1)]);
                }
                if l.regraded_vertices > 0 {
                    retries += 1;
                }
                for (i, &slot) in tile.slots.iter().enumerate() {
                    if slot != ROAD {
                        continue;
                    }
                    for t in &l.trees {
                        let dx = (t.at[0].abs() - (i % W) as f64 - 0.5).abs() - 0.5;
                        let dz = (t.at[2].abs() - (i / W) as f64 - 0.5).abs() - 0.5;
                        assert!(dx.max(0.).hypot(dz.max(0.)) >= t.height * 0.24 + 0.09999);
                    }
                }
                for s in &l.sites {
                    assert_eq!(s.route.first(), Some(&s.door));
                    assert_eq!(s.route.last(), Some(&ACCESS));
                    for p in s.route.windows(2) {
                        assert_eq!(p[0].0.abs_diff(p[1].0) + p[0].1.abs_diff(p[1].1), 1);
                    }
                    for &p in &s.route {
                        assert_eq!(tile.slots[id(p)], ROAD);
                        assert!(tile.slope(p) <= GRADE && tile.center(p) > WATER + 0.15);
                    }
                }
                for (i, t) in l.trees.iter().enumerate() {
                    for u in &l.trees[..i] {
                        assert!(
                            (u.at[0] - t.at[0]).hypot(u.at[2] - t.at[2])
                                >= (t.height + u.height) * 0.24 + 0.07999
                        );
                    }
                    for s in &l.sites {
                        assert!(
                            (s.center[0] - t.at[0])
                                .abs()
                                .max((s.center[2] - t.at[2]).abs())
                                > 3.
                        );
                    }
                }
            }
        }
        assert!(retries > 0);
    }
    #[test]
    fn blocked_goal_fails() {
        let tile = Tile::new(47, &Stream(23), 0, 0);
        let mut blocked = vec![false; W * D];
        blocked[id(ACCESS)] = true;
        assert!(
            route(&tile, &blocked, (7, 0), &mut 0)
                .unwrap_err()
                .contains("no dry")
        );
    }
}
