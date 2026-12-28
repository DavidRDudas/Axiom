use super::*;
use std::collections::BTreeMap;

/// Explicit limits for repair without moving any surface points.
#[derive(Debug, Copy, Clone)]
pub struct RepairPolicy {
    pub max_removed_duplicates: usize,
    pub max_flipped_faces: usize,
}

#[derive(Debug, Serialize)]
pub struct RepairPlan {
    pub before: Report,
    pub after: Report,
    pub removed_faces: Vec<usize>,
    pub flipped_faces: Vec<usize>,
    pub max_surface_deviation_m: f64,
    pub rejection: Option<String>,
    #[serde(skip)]
    candidate: Mesh,
}

impl RepairPlan {
    pub fn candidate(&self) -> &Mesh {
        &self.candidate
    }
    pub fn accept(self) -> Result<Mesh> {
        if let Some(reason) = self.rejection {
            return Err(reason);
        }
        Ok(self.candidate)
    }
}

impl Mesh {
    /// Dry run. No vertex moves, edge joins or hole filling.
    pub fn plan_repair(&self, policy: RepairPolicy) -> Result<RepairPlan> {
        let before = self.inspect();
        if before.triangles == 0 || before.degenerate_faces != 0 || before.unused_vertices != 0 {
            return Err("requires referenced vertices and non-degenerate triangles".into());
        }
        let mut unique = BTreeMap::new();
        let mut removed_faces = vec![];
        let mut ids = vec![];
        let mut faces = vec![];
        let mut edges = Vec::new();
        for (i, &f) in self.triangles.iter().enumerate() {
            let mut key = f;
            key.sort_unstable();
            if let Some(original) = unique.insert(key, i) {
                if let Some(labels) = self.labels()
                    && labels[original].material != labels[i].material
                {
                    return Err(format!(
                        "faces {original} and {i} have conflicting material slots"
                    ));
                }
                removed_faces.push(i);
                continue;
            }
            let index = faces.len();
            ids.push(i);
            faces.push(f);
            for j in 0..3 {
                let (a, b) = (f[j], f[(j + 1) % 3]);
                edges.push((a.min(b), a.max(b), index, a < b));
            }
        }
        drop(unique);
        edges.sort_unstable();
        let mut links = vec![Vec::new(); faces.len()];
        for group in edges.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1) {
            let [a, b] = group else {
                return Err("would need to alter boundaries or non-manifold edges".into());
            };
            let opposite_flips = a.3 == b.3;
            links[a.2].push((b.2, opposite_flips));
            links[b.2].push((a.2, opposite_flips));
        }
        drop(edges);
        let mut flips = vec![None; faces.len()];
        for seed in 0..faces.len() {
            if flips[seed].is_some() {
                continue;
            }
            flips[seed] = Some(false);
            let mut queue = vec![seed];
            while let Some(i) = queue.pop() {
                for &(j, invert) in &links[i] {
                    let flip = flips[i].unwrap() ^ invert;
                    match flips[j] {
                        None => {
                            flips[j] = Some(flip);
                            queue.push(j);
                        }
                        Some(old) if old != flip => return Err("orientation conflict".into()),
                        _ => (),
                    }
                }
            }
        }
        for (f, flip) in faces.iter_mut().zip(flips) {
            if flip == Some(true) {
                f.swap(1, 2);
            }
        }
        let mut candidate = Mesh {
            labels: self
                .labels()
                .map(|labels| ids.iter().map(|&i| labels[i].clone()).collect()),
            positions: self.positions.clone(),
            triangles: faces.into(),
            checks: Arc::default(),
        };
        let scan = Bvh::new(&candidate).scan_all(DEFAULT_SCAN_BUDGET);
        if !scan.complete || scan.suspect_pairs != 0 {
            return Err("unsafe to orient intersecting or unverified shells".into());
        }
        for shell in candidate.shell_report(DEFAULT_SCAN_BUDGET)? {
            if !shell.orientation_ok {
                candidate.checks = Arc::default();
                let faces = Arc::make_mut(&mut candidate.triangles);
                for f in shell.faces {
                    faces[f].swap(1, 2);
                }
            }
        }
        let after = candidate.inspect();
        let flipped_faces: Vec<_> = ids
            .iter()
            .copied()
            .zip(candidate.triangles.iter())
            .filter_map(|(id, f)| (self.triangles[id] != *f).then_some(id))
            .collect();
        let rejection = if removed_faces.len() > policy.max_removed_duplicates
            || flipped_faces.len() > policy.max_flipped_faces
        {
            Some("repair exceeds authorized face changes".into())
        } else if !after.passes_basic_checks {
            Some("candidate fails topology checks".into())
        } else {
            candidate.check_intersections().err()
        };
        // Surviving faces have identical unordered index triples. Every removed triple
        // still occurs once, and the position storage is shared. The surface set is unchanged.
        Ok(RepairPlan {
            before,
            after,
            removed_faces,
            flipped_faces,
            max_surface_deviation_m: 0.,
            rejection,
            candidate,
        })
    }
}

#[test]
fn explicit_policy_and_original_survives() {
    let clean = cuboid(Point::ONE).unwrap();
    let mut faces = clean.triangles().to_vec();
    faces[0].swap(1, 2);
    faces.push(faces[3]);
    let bad = Mesh::new(clean.positions().to_vec(), faces).unwrap();
    let mut policy = RepairPolicy {
        max_removed_duplicates: 1,
        max_flipped_faces: 0,
    };
    assert!(bad.plan_repair(policy).unwrap().accept().is_err());
    policy.max_flipped_faces = 1;
    let plan = bad.plan_repair(policy).unwrap();
    assert_eq!(plan.removed_faces, [12]);
    assert_eq!(plan.flipped_faces, [0]);
    assert_eq!(plan.accept().unwrap().triangles(), clean.triangles());
    assert_eq!(bad.inspect().duplicate_faces, 1);
    let open = Mesh::new(clean.positions().to_vec(), clean.triangles()[1..].to_vec()).unwrap();
    assert!(open.plan_repair(policy).is_err());
}

#[test]
fn preserve_material_on_duplicate_repair() {
    let clean = cuboid(Point::ONE).unwrap();
    let mut faces = clean.triangles().to_vec();
    faces.push(faces[1]);
    let duplicate = Mesh::new(clean.positions().to_vec(), faces)
        .unwrap()
        .with_material(2);
    let policy = RepairPolicy {
        max_removed_duplicates: 1,
        max_flipped_faces: 0,
    };
    let fixed = duplicate.plan_repair(policy).unwrap().accept().unwrap();
    assert_eq!(fixed.labels().unwrap(), &duplicate.labels().unwrap()[..12]);
    let mut labels = duplicate.labels().unwrap().to_vec();
    labels[12].material = 1;
    let ambiguous = duplicate.with_labels(labels).unwrap();
    assert!(
        ambiguous
            .plan_repair(policy)
            .unwrap_err()
            .contains("conflicting material")
    );
}
