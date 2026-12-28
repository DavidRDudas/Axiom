//! Scene hierarchy, semantic queries, constraint compilation and world snapshots.
use axiom_constraints::{self as solver, Distance, Relation, Row};
use axiom_geometry::{Bounds, Mesh, Part, Point, Rotation, Transform};
use serde::Serialize;
mod clearance;
mod frames;
pub use clearance::Clearance;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub use axiom_constraints::Report as SolveReport;
pub use axiom_constraints::linkage;
pub use axiom_constraints::rotation::Report as RotationReport;
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, Serialize)]
pub struct Directive {
    pub line: usize,
    pub op: String,
    pub names: Vec<String>,
    pub values: Vec<f64>,
    pub weight: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entity {
    pub id: String,
    pub category: String,
    pub prototype: Option<String>,
    pub tags: BTreeSet<String>,
    pub parent: String,
    pub children: Vec<String>,
    pub local: Point,
    pub world: Point,
    pub local_rotation: Rotation,
    pub world_rotation: Rotation,
    #[serde(skip)]
    parent_rotation: Rotation,
    #[serde(skip)]
    oriented_bounds: Option<Bounds>,
    pub anchors: BTreeMap<String, Point>,
    pub local_bounds: Option<Bounds>,
    pub group: bool,
}
impl Entity {
    fn new(name: &str, category: &str, parent: &str, offset: Point, group: bool) -> Self {
        Self {
            id: name.into(),
            category: category.into(),
            prototype: None,
            parent: parent.into(),
            local: offset,
            world: Point::ZERO,
            local_rotation: Rotation::IDENTITY,
            world_rotation: Rotation::IDENTITY,
            parent_rotation: Rotation::IDENTITY,
            oriented_bounds: None,
            group,
            local_bounds: None,
            children: vec![],
            tags: BTreeSet::new(),
            anchors: BTreeMap::new(),
        }
    }
    pub fn world_anchor(&self, name: &str) -> Result<Point> {
        let offset = if let Some(p) = self.anchors.get(name) {
            *p
        } else if name == "origin" {
            Point::ZERO
        } else {
            let b = self
                .local_bounds
                .ok_or("cannot use bounds on an empty part or group")?;
            let mut p = b.min + b.size() * 0.5;
            match name {
                "center" => (),
                "bottom" => p.y = b.min.y,
                "top" => p.y = b.max.y,
                "left" => p.x = b.min.x,
                "right" => p.x = b.max.x,
                "front" => p.z = b.max.z,
                "back" => p.z = b.min.z,
                _ => return Err(format!("unknown anchor {}.{name}", self.id)),
            }
            p
        };
        Ok(self.world + self.world_rotation * offset)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Scene {
    pub entities: BTreeMap<String, Entity>,
    pub constraints: Vec<Directive>,
    pub solve: SolveReport,
    pub clearances: Vec<Clearance>,
    pub rotation: solver::rotation::Report,
}

pub struct Solved {
    #[cfg(feature = "assembly-timing")]
    pub timing: SceneTiming,
    pub scene: Scene,
    pub parts: Vec<Part>,
    pub cache: SceneCache,
    pub reused_placements: usize,
}

#[cfg(feature = "assembly-timing")]
#[derive(Clone, Debug, Default, Serialize)]
pub struct SceneTiming {
    /// (reused projections, charged bytes) per solve domain.
    pub frame_projections: (usize, usize),
    pub translation_projections: (usize, usize),
    pub hierarchy_us: u128,
    pub frames_us: u128,
    pub compile_us: u128,
    pub translation_us: u128,
    pub placement_us: u128,
}
pub struct SceneCache {
    solver: solver::Cache,
    pub rotation: solver::rotation::Cache,
    clearances: Vec<Clearance>,
    placements: Vec<Arc<Placement>>,
}

/// Reusable numerical data that need not be pinned by history or checkpoints.
pub struct ProjectionStores {
    translation: solver::ProjectionStore,
    rotation: solver::ProjectionStore,
}

impl ProjectionStores {
    pub fn charged_bytes(&self) -> usize {
        self.translation.stats().1 + self.rotation.stats().1
    }
}

struct Placement {
    name: String,
    pose: Transform,
    rotation: Rotation,
    source: Mesh,
    placed: Mesh,
    local_bounds: Option<Bounds>,
    oriented_bounds: Option<Bounds>,
}

impl SceneCache {
    /// Only plans owned directly by this cache, excluding detached stores.
    pub fn projection_bytes(&self) -> usize {
        self.solver.projection_stats().1 + self.rotation.projection_stats().1
    }

    pub fn take_projections(&mut self) -> ProjectionStores {
        ProjectionStores {
            translation: self.solver.take_projections(),
            rotation: self.rotation.take_projections(),
        }
    }

    // Sessions emit parts in program order. Check identity as well, since
    // independent scene callers can change names, order or part count.
    fn matching(&self, i: usize, part: &Part) -> Option<&Arc<Placement>> {
        self.placements
            .get(i)
            .filter(|old| old.name == part.name && old.source.shares_geometry(&part.mesh))
    }
}
#[derive(Debug)]
pub struct Failure {
    pub line: usize,
    pub message: String,
    pub report: Option<Box<SolveReport>>,
    pub rotation: Option<Box<RotationReport>>,
}

fn xyz(args: &[f64]) -> Result<Point> {
    if args.len() != 3 || args.iter().any(|v| !v.is_finite() || v.abs() > 1e50) {
        return Err("expected three finite lengths".into());
    }
    Ok(Point::from_slice(args))
}
fn axis(s: &str) -> Result<usize> {
    match s {
        "x" => Ok(0),
        "y" => Ok(1),
        "z" => Ok(2),
        _ => Err("expected axis x, y or z".into()),
    }
}
fn fail(line: usize, message: impl Into<String>) -> Failure {
    Failure {
        rotation: None,
        line,
        message: message.into(),
        report: None,
    }
}

impl Scene {
    pub fn select<'a>(
        &'a self,
        category: &'a str,
        tag: Option<&'a str>,
    ) -> impl Iterator<Item = &'a Entity> {
        self.entities
            .values()
            .filter(move |e| e.category == category && tag.is_none_or(|t| e.tags.contains(t)))
    }
    /// Group offsets compose along the parent chain. Only active parts enter the numerical system.
    pub fn build(parts: Vec<Part>, rules: Vec<Directive>) -> std::result::Result<Solved, Failure> {
        Self::build_cached(parts, rules, None)
    }
    pub fn build_cached(
        parts: Vec<Part>,
        rules: Vec<Directive>,
        previous: Option<&SceneCache>,
    ) -> std::result::Result<Solved, Failure> {
        Self::build_with_projections(parts, rules, previous, None)
    }

    /// Keep placements, clearances and solution blocks bound to the source
    /// revision. Only exact coefficient matches may use the session stores.
    pub fn build_with_projections(
        parts: Vec<Part>,
        rules: Vec<Directive>,
        previous: Option<&SceneCache>,
        stores: Option<&ProjectionStores>,
    ) -> std::result::Result<Solved, Failure> {
        #[cfg(feature = "assembly-timing")]
        let start = std::time::Instant::now();
        let mut nodes = BTreeMap::new();
        let mut lines = BTreeMap::new();
        for (i, p) in parts.iter().enumerate() {
            let mut node = Entity::new(&p.name, "part", "root", Point::ZERO, false);
            node.local_bounds = previous
                .and_then(|c| c.matching(i, p))
                .map_or_else(|| p.mesh.bounds(), |old| old.local_bounds);
            if p.name == "root" || nodes.insert(p.name.clone(), node).is_some() {
                return Err(fail(1, "duplicate or reserved part id"));
            }
        }
        let mut described = BTreeSet::new();
        let mut constraints = vec![];
        for d in rules {
            let names: Vec<_> = d.names.iter().map(String::as_str).collect();
            let line = d.line;
            let invalid = |s: &str| fail(line, s);
            if d.weight.is_some() && matches!(d.op.as_str(), "group" | "part" | "tag" | "anchor") {
                return Err(invalid("metadata cannot be weighted"));
            }
            match (d.op.as_str(), names.as_slice()) {
                ("group", [id, parent]) => {
                    let pos = xyz(&d.values).map_err(|e| fail(line, e))?;
                    if *id == "root"
                        || nodes
                            .insert(
                                id.to_string(),
                                Entity::new(id, "assembly", parent, pos, true),
                            )
                            .is_some()
                    {
                        return Err(invalid("duplicate or reserved group"));
                    }
                    lines.insert(id.to_string(), line);
                }
                ("member", [id, parent]) if d.values.is_empty() => {
                    if let Some(e) = nodes.get_mut(*id)
                        && !e.group
                        && !described.contains(*id)
                    {
                        e.parent = parent.to_string();
                    }
                }
                ("prototype", [id, template]) if d.values.is_empty() => {
                    let e = nodes
                        .get_mut(*id)
                        .filter(|e| e.group)
                        .ok_or_else(|| invalid("unknown template instance"))?;
                    e.prototype = Some(template.to_string());
                }
                ("part", [id, kind, parent]) if d.values.is_empty() => {
                    let node = nodes
                        .get_mut(*id)
                        .ok_or_else(|| invalid("part must reference an output mesh"))?;
                    if node.group || !described.insert(id.to_string()) {
                        return Err(invalid("part already described or a group"));
                    }
                    node.category = kind.to_string();
                    node.parent = parent.to_string();
                    lines.insert(id.to_string(), line);
                }
                ("tag", [id, tag]) if d.values.is_empty() => {
                    nodes
                        .get_mut(*id)
                        .ok_or_else(|| invalid("unknown tag target"))?
                        .tags
                        .insert(tag.to_string());
                }
                ("anchor", [id, key]) => {
                    let pos = xyz(&d.values).map_err(|e| fail(line, e))?;
                    let node = nodes
                        .get_mut(*id)
                        .ok_or_else(|| invalid("unknown anchor target"))?;
                    if matches!(
                        *key,
                        "origin"
                            | "center"
                            | "top"
                            | "bottom"
                            | "left"
                            | "right"
                            | "front"
                            | "back"
                    ) || node.anchors.insert(key.to_string(), pos).is_some()
                    {
                        return Err(invalid("duplicate or reserved anchor"));
                    }
                }
                _ => constraints.push(d),
            }
        }
        #[cfg(feature = "assembly-timing")]
        let frames_start = std::time::Instant::now();
        let (rotation, angular_cache) = frames::prepare(
            &mut nodes,
            &constraints,
            &lines,
            previous.map(|c| &c.rotation),
            stores.map(|p| &p.rotation),
        )?;
        #[cfg(feature = "assembly-timing")]
        let compile_start = std::time::Instant::now();
        for (i, p) in parts.iter().enumerate() {
            let e = nodes.get_mut(&p.name).unwrap();
            e.oriented_bounds = if e.world_rotation == Rotation::IDENTITY {
                e.local_bounds
            } else if let Some(old) = previous.and_then(|c| c.matching(i, p))
                && old.rotation.to_array().map(f64::to_bits)
                    == e.world_rotation.to_array().map(f64::to_bits)
            {
                old.oriented_bounds
            } else {
                p.mesh
                    .positions()
                    .iter()
                    .map(|v| e.world_rotation * *v)
                    .map(|v| Bounds { min: v, max: v })
                    .reduce(|a, b| Bounds {
                        min: a.min.min(b.min),
                        max: a.max.max(b.max),
                    })
            };
        }
        let mut system = System {
            nodes: &nodes,
            indices: BTreeMap::new(),
            rows: vec![],
            distances: vec![],
        };
        let mut pairs = vec![];
        for d in &constraints {
            if d.op == "clearance" {
                let ([a, b], [dist]) = (d.names.as_slice(), d.values.as_slice()) else {
                    return Err(fail(d.line, "expected clearance(a,b,length)"));
                };
                if a == b || !dist.is_finite() || *dist <= 1e-9 || d.weight.is_some() {
                    return Err(fail(
                        d.line,
                        "clearance requires distinct parts and a hard minimum greater than 1 nm",
                    ));
                }
                let a = system.body(a).map_err(|e| fail(d.line, e))?.0;
                let b = system.body(b).map_err(|e| fail(d.line, e))?.0;
                pairs.push(clearance::Pair { d, a, b });
                continue;
            }
            if matches!(
                d.op.as_str(),
                "orient" | "parallel" | "perpendicular" | "angle"
            ) {
                continue;
            }
            system.add(d).map_err(|e| fail(d.line, e))?;
        }
        let n = 3 * system.indices.len();
        let first = constraints.first().map_or(1, |d| d.line);
        #[cfg(feature = "assembly-timing")]
        let translation_start = std::time::Instant::now();
        let (solution, solver, clearances) = clearance::resolve(
            &mut system,
            &parts,
            &pairs,
            previous,
            stores.map(|p| &p.translation),
            first,
        )?;
        let mut solve = solution.report;
        let free = 3 * parts.len() - n;
        solve.variables += free;
        solve.degrees_of_freedom += free;
        if !solve.converged {
            let line = solve
                .conflicts
                .first()
                .and_then(|id| id.split(':').next()?.parse().ok())
                .unwrap_or(first);
            return Err(Failure {
                line,
                rotation: None,
                message: if solve.conflicts.is_empty() {
                    "solver did not settle within the iteration limit, simplify the relationships or adjust anchor offsets".into()
                } else {
                    format!(
                        "unsolved relationships {:?}, review offsets, dimensions or soften a target",
                        solve.conflicts
                    )
                },
                report: Some(Box::new(solve)),
            });
        }
        #[cfg(feature = "assembly-timing")]
        let placement_start = std::time::Instant::now();
        for (id, i) in system.indices {
            let node = nodes.get_mut(&id).unwrap();
            let offset = Point::from_slice(&solution.coordinates[i..]);
            node.local += node.parent_rotation.conjugate() * offset;
            node.world += offset;
        }
        let mut parts = parts;
        let mut placements = Vec::with_capacity(parts.len());
        let mut reused_placements = 0;
        for (i, p) in parts.iter_mut().enumerate() {
            let e = &nodes[&p.name];
            let t = Transform::from_rotation_translation(e.world_rotation, e.world);
            if let Some(old) = previous
                .and_then(|c| c.matching(i, p))
                .filter(|old| old.pose == t)
            {
                p.mesh = old
                    .placed
                    .clone()
                    .with_labels_from(&p.mesh)
                    .map_err(|e| fail(first, e))?;
                placements.push(Arc::clone(old));
                reused_placements += 1;
                continue;
            }
            let source = p.mesh.clone();
            if t != Transform::IDENTITY {
                p.mesh = p.mesh.transformed(t).map_err(|e| fail(first, e))?
            }
            placements.push(Arc::new(Placement {
                name: p.name.clone(),
                pose: t,
                rotation: e.world_rotation,
                source,
                placed: p.mesh.clone(),
                local_bounds: e.local_bounds,
                oriented_bounds: e.oriented_bounds,
            }));
        }
        Ok(Solved {
            #[cfg(feature = "assembly-timing")]
            timing: SceneTiming {
                frame_projections: angular_cache.projection_stats(),
                translation_projections: solver.projection_stats(),
                hierarchy_us: (frames_start - start).as_micros(),
                frames_us: (compile_start - frames_start).as_micros(),
                compile_us: (translation_start - compile_start).as_micros(),
                translation_us: (placement_start - translation_start).as_micros(),
                placement_us: placement_start.elapsed().as_micros(),
            },
            cache: SceneCache {
                solver,
                rotation: angular_cache,
                placements,
                clearances: clearances.clone(),
            },
            scene: Self {
                entities: nodes,
                constraints,
                solve,
                rotation,
                clearances,
            },
            parts,
            reused_placements,
        })
    }
}

struct System<'a> {
    nodes: &'a BTreeMap<String, Entity>,
    indices: BTreeMap<String, usize>,
    rows: Vec<Row>,
    distances: Vec<Distance>,
}
impl System<'_> {
    fn body(&mut self, name: &str) -> Result<(usize, &Entity)> {
        let e = self
            .nodes
            .get(name)
            .filter(|n| !n.group && n.local_bounds.is_some())
            .ok_or_else(|| format!("expected nonempty output part '{name}'"))?;
        let i = self.indices.len() * 3;
        let k = *self.indices.entry(name.to_owned()).or_insert(i);
        Ok((k, e))
    }
    fn locate(&mut self, name: &str, key: &str) -> Result<(usize, Point)> {
        let (i, n) = self.body(name)?;
        Ok((i, n.world_anchor(key)?))
    }
    fn bound(&mut self, name: &str, k: usize, max: bool) -> Result<(usize, Point)> {
        let (i, node) = self.body(name)?;
        let b = node
            .oriented_bounds
            .ok_or("cannot constrain empty bounds")?;
        let mut p = node.world;
        p[k] += if max { b.max[k] } else { b.min[k] };
        Ok((i, p))
    }
    fn add(&mut self, d: &Directive) -> Result<()> {
        let names: Vec<_> = d.names.iter().map(String::as_str).collect();
        let label = format!("{}:{}({})", d.line, d.op, names.join(","));
        let mut rows = vec![];
        let mut eq = |k: usize, terms: Vec<(usize, f64)>, target: f64, relation| {
            rows.push(Row {
                id: format!("{}.{}", label, ["x", "y", "z"][k]),
                terms,
                target,
                relation,
                weight: d.weight,
            })
        };
        let args = d.values.as_slice();
        use Relation::*;
        match (d.op.as_str(), names.as_slice(), args) {
            ("pin", [a], v) => {
                let (i, node) = self.body(a)?;
                let target = node.parent_rotation * xyz(v)?;
                for k in 0..3 {
                    eq(k, vec![(i + k, 1.)], target[k], Equal)
                }
            }
            ("ground", [a], [] | [_]) => {
                let (i, p) = self.bound(a, 1, false)?;
                eq(
                    1,
                    vec![(i + 1, 1.)],
                    args.first().copied().unwrap_or(0.) - p.y,
                    Equal,
                )
            }
            ("concentric", [a, ax, b, _], []) => {
                let (i, p) = self.locate(a, "center")?;
                let (j, q) = self.locate(b, "center")?;
                let k = axis(ax)?;
                for r in [(k + 1) % 3, (k + 2) % 3] {
                    let v = self.nodes[*a].world_rotation * Point::AXES[r];
                    let terms = (0..3)
                        .flat_map(|h| [(i + h, v[h]), (j + h, -v[h])])
                        .collect();
                    eq(r, terms, v.dot(q - p), Equal);
                }
            }
            ("mate", [a, s, b, t], v) | ("hinge", [a, s, b, t, _], v) => {
                let (i, p) = self.locate(a, s)?;
                let (j, q) = self.locate(b, t)?;
                let delta = if v.is_empty() || d.op == "hinge" {
                    Point::ZERO
                } else {
                    self.nodes[*b].world_rotation * xyz(v)?
                };
                for k in 0..3 {
                    eq(
                        k,
                        vec![(i + k, 1.), (j + k, -1.)],
                        q[k] + delta[k] - p[k],
                        Equal,
                    )
                }
            }
            ("align", [a, s, b, t, ax], [] | [_]) => {
                let (i, p) = self.locate(a, s)?;
                let (j, q) = self.locate(b, t)?;
                let k = axis(ax)?;
                eq(
                    k,
                    vec![(i + k, 1.), (j + k, -1.)],
                    q[k] + args.first().copied().unwrap_or(0.) - p[k],
                    Equal,
                )
            }
            ("distance", [a, s, b, t], [len]) if d.weight.is_none() => {
                let (i, p) = self.locate(a, s)?;
                let (j, q) = self.locate(b, t)?;
                if *len == 0. {
                    for k in 0..3 {
                        eq(k, vec![(i + k, 1.), (j + k, -1.)], q[k] - p[k], Equal)
                    }
                } else {
                    self.distances.push(Distance {
                        id: label.clone(),
                        axes: std::array::from_fn(|k| vec![(i + k, 1.), (j + k, -1.)]),
                        offset: (p - q).to_array(),
                        target: *len,
                    })
                }
            }
            ("gap" | "min_gap" | "max_gap", [a, b, ax], [gap]) => {
                let k = axis(ax)?;
                let (i, p) = self.bound(a, k, true)?;
                let (j, q) = self.bound(b, k, false)?;
                let sign = if d.op == "max_gap" { -1. } else { 1. };
                eq(
                    k,
                    vec![(j + k, sign), (i + k, -sign)],
                    sign * (gap + p[k] - q[k]),
                    if d.op == "gap" { Equal } else { AtLeast },
                );
            }
            ("inside", [a, b], [margin]) if *margin >= 0. => {
                for k in 0..3 {
                    for sign in [-1., 1.] {
                        let (i, p) = self.bound(a, k, sign < 0.)?;
                        let (j, q) = self.bound(b, k, sign < 0.)?;
                        eq(
                            k,
                            vec![(i + k, sign), (j + k, -sign)],
                            margin + sign * (q[k] - p[k]),
                            AtLeast,
                        )
                    }
                }
            }
            ("midpoint", [a, b, c, ax], []) => {
                let (i, p) = self.locate(a, "center")?;
                let (j, q) = self.locate(b, "center")?;
                let (l, r) = self.locate(c, "center")?;
                let k = axis(ax)?;
                eq(
                    k,
                    vec![(i + k, 1.), (j + k, -0.5), (l + k, -0.5)],
                    (q[k] + r[k]) * 0.5 - p[k],
                    Equal,
                )
            }
            _ => {
                return Err(format!(
                    "invalid arguments to {}, see axiom spec constraints",
                    d.op
                ));
            }
        }
        self.rows.extend(rows);
        Ok(())
    }
}
