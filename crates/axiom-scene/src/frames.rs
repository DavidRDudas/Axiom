use super::*;
use axiom_constraints::rotation::{self, Rule, Target};
pub(super) fn angular(op: &str) -> bool {
    matches!(
        op,
        "angle" | "parallel" | "perpendicular" | "concentric" | "hinge"
    )
}

pub(super) fn prepare(
    nodes: &mut BTreeMap<String, Entity>,
    rules: &[Directive],
    lines: &BTreeMap<String, usize>,
    previous: Option<&rotation::Cache>,
    projections: Option<&solver::ProjectionStore>,
) -> std::result::Result<(rotation::Report, rotation::Cache), Failure> {
    let mut locked = BTreeSet::new();
    let mut active = BTreeSet::new();
    for d in rules {
        if d.op == "orient" {
            let [name] = d.names.as_slice() else {
                return Err(fail(d.line, "expected frame id"));
            };
            let a = xyz(&d.values).map_err(|_| fail(d.line, "expected three rotation angles"))?;
            if d.weight.is_some() || !locked.insert(name.as_str()) {
                return Err(fail(d.line, "expected a single hard orientation per frame"));
            }
            let e = nodes
                .get_mut(name)
                .ok_or_else(|| fail(d.line, format!("unknown frame {name}")))?;
            e.local_rotation = (Rotation::from_rotation_z(a.z)
                * Rotation::from_rotation_y(a.y)
                * Rotation::from_rotation_x(a.x))
            .normalize();
        } else if angular(&d.op) {
            if d.weight.is_some() || d.names.len() < 4 {
                return Err(fail(
                    d.line,
                    "expected two frames and a hard angular constraint",
                ));
            }
            active.insert(d.names[0].as_str());
            active.insert(d.names[2].as_str());
        }
    }

    // The hierarchy depends only on local transforms, never on solved world
    // poses. A small group index lets us walk parts once in stable ID order.
    struct Group {
        parent: String,
        local: Point,
        rotation: Rotation,
        children: Vec<String>,
    }
    let mut groups: BTreeMap<_, _> = nodes
        .values()
        .filter(|e| e.group)
        .map(|e| {
            (
                e.id.clone(),
                Group {
                    parent: e.parent.clone(),
                    local: e.local,
                    rotation: e.local_rotation,
                    children: vec![],
                },
            )
        })
        .collect();
    for e in nodes.values_mut() {
        let line = || lines.get(&e.id).copied().unwrap_or(1);
        let mut key = e.parent.as_str();
        if key != "root" {
            groups
                .get_mut(key)
                .ok_or_else(|| fail(line(), format!("unknown parent group {key}")))?
                .children
                .push(e.id.clone());
        }
        let mut offset = e.local;
        let mut rotation = Rotation::IDENTITY;
        let mut visited = BTreeSet::new();
        while key != "root" {
            if !visited.insert(key) {
                return Err(fail(line(), format!("parent cycle through {key}")));
            }
            if visited.len() > 128 {
                return Err(fail(line(), "assembly nesting exceeds 128"));
            }
            let g = groups
                .get(key)
                .ok_or_else(|| fail(line(), format!("unknown parent group {key}")))?;
            offset = g.local + g.rotation * offset;
            rotation = (g.rotation * rotation).normalize();
            key = &g.parent;
        }
        e.world = offset;
        e.parent_rotation = rotation;
        e.world_rotation = (rotation * e.local_rotation).normalize();
    }
    for (id, g) in groups {
        nodes.get_mut(&id).unwrap().children = g.children;
    }
    let mut ids = BTreeMap::from([("root", 0)]);
    let mut fixed = vec![true];
    let mut q = vec![Rotation::IDENTITY];
    for name in active {
        if let Some(e) = nodes.get(name) {
            ids.insert(name, q.len());
            fixed.push(e.group || locked.contains(name));
            q.push(e.world_rotation);
        }
    }
    let mut angular_rules = vec![];
    for d in rules.iter().filter(|d| angular(&d.op)) {
        let n = &d.names;
        let resolve = |id: &str| {
            ids.get(id)
                .copied()
                .ok_or_else(|| fail(d.line, format!("unknown frame {id}")))
        };
        let (a, b) = (resolve(&n[0])?, resolve(&n[2])?);
        let dir = |s: &str| axis(s).map(|k| Point::AXES[k]).map_err(|e| fail(d.line, e));
        let target = match (d.op.as_str(), n.len(), d.values.as_slice()) {
            ("hinge", 5, [t]) => Target::Frame(Rotation::from_axis_angle(dir(&n[4])?, *t)),
            ("parallel" | "concentric", 4, []) => Target::Angle(dir(&n[1])?, dir(&n[3])?, 0.),
            ("perpendicular", 4, []) => {
                Target::Angle(dir(&n[1])?, dir(&n[3])?, std::f64::consts::FRAC_PI_2)
            }
            ("angle", 4, [t]) if (0.0..=std::f64::consts::PI).contains(t) => {
                Target::Angle(dir(&n[1])?, dir(&n[3])?, *t)
            }
            _ => {
                return Err(fail(
                    d.line,
                    "invalid rotation rule or angle outside 0..180 degrees",
                ));
            }
        };
        angular_rules.push(Rule {
            id: format!("{}:{}({})", d.line, d.op, n.join(",")),
            a,
            b,
            target,
        });
    }
    let (report, cache) = rotation::solve_frames_with_projections(
        &mut q,
        &fixed,
        &angular_rules,
        previous,
        projections,
    )
    .map_err(|e| fail(rules.first().map_or(1, |d| d.line), e))?;
    if !report.converged {
        let (label, err) = report
            .residuals_rad
            .iter()
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .unwrap();
        let mut failure = fail(
            label.split(':').next().unwrap().parse().unwrap_or(1),
            format!(
                "rotation conflict {label}, residual {err:.6e} rad. Review locked frames and axis directions"
            ),
        );
        failure.rotation = Some(Box::new(report));
        return Err(failure);
    }
    for (id, i) in ids {
        if let Some(e) = nodes.get_mut(id) {
            e.world_rotation = q[i];
            e.local_rotation = (e.parent_rotation.conjugate() * q[i]).normalize();
        }
    }
    Ok((report, cache))
}
