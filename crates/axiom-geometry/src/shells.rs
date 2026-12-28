use super::*;

#[derive(Debug, Serialize, Clone)]
pub struct Shell {
    pub first_face: u32,
    pub signed_volume: f64,
    pub depth: usize,
    pub orientation_ok: bool,
    pub bounds: Bounds,
    #[serde(skip)]
    pub faces: Vec<usize>,
}

impl Bounds {
    pub fn contains(self, p: Point) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }
}
impl Mesh {
    // A single component has no containment queries. Keep the independent
    // face-zero reference and summation order of the general shell pass.
    fn single_volume(&self, budget: usize) -> Result<f64> {
        if budget == 0 {
            return Err("shell pair budget exhausted".into());
        }
        Ok(*self.checks.single_shell_volume.get_or_init(|| {
            let o = self.triangle_points(0)[0];
            let mut volume = 0.;
            for i in 0..self.triangles.len() {
                let [a, b, c] = self.triangle_points(i);
                volume += (a - o).dot((b - o).cross(c - o)) / 6.;
            }
            volume
        }))
    }
    pub fn triangle_points(&self, id: usize) -> [Point; 3] {
        self.triangles[id].map(|v| self.positions[v as usize])
    }
    pub fn shell_report(&self, budget: usize) -> Result<Vec<Shell>> {
        let (report, roots) = self.component_report();
        if !report.watertight {
            return Err("shell classification requires closed manifolds".into());
        }
        if report.components == 1 {
            let signed_volume = self.single_volume(budget)?;
            return Ok(vec![Shell {
                first_face: 0,
                signed_volume,
                depth: 0,
                orientation_ok: signed_volume > 0.,
                bounds: report.bounds.unwrap(),
                faces: (0..report.triangles).collect(),
            }]);
        }
        let mut ids = vec![usize::MAX; roots.len().max(1)];
        let mut groups = Vec::<Shell>::new();
        for i in 0..self.triangles.len() {
            let key = if roots.is_empty() { 0 } else { roots[i] };
            let id = &mut ids[key as usize];
            let [a, b, c] = self.triangle_points(i);
            if *id == usize::MAX {
                *id = groups.len();
                groups.push(Shell {
                    first_face: i as u32,
                    faces: vec![],
                    bounds: Bounds { min: a, max: a },
                    signed_volume: 0.,
                    depth: 0,
                    orientation_ok: false,
                })
            }
            let shell = &mut groups[*id];
            let o = self.triangle_points(shell.first_face as usize)[0];
            shell.faces.push(i);
            shell.signed_volume += (a - o).dot((b - o).cross(c - o)) / 6.;
            shell.bounds.min = shell.bounds.min.min(a).min(b).min(c);
            shell.bounds.max = shell.bounds.max.max(a).max(b).max(c);
        }
        let mut work = 0;
        for i in 0..groups.len() {
            let p = self.triangle_points(groups[i].first_face as usize)[0];
            let mut depth = 0;
            for (j, outer) in groups.iter().enumerate() {
                work += 1;
                if work > budget {
                    return Err("shell pair budget exhausted".into());
                }
                if i == j || !outer.bounds.contains(p) {
                    continue;
                }
                work += outer.faces.len();
                if work > budget {
                    return Err("shell point-location budget exhausted".into());
                }
                depth += usize::from(
                    outer
                        .faces
                        .iter()
                        .filter(|&&f| predicate::ray_crossing(p, self.triangle_points(f)))
                        .count()
                        % 2
                        == 1,
                );
            }
            let item = &mut groups[i];
            item.depth = depth;
            item.orientation_ok =
                item.signed_volume != 0. && (item.signed_volume > 0.) == (depth % 2 == 0);
        }
        Ok(groups)
    }
    pub fn check_shells(&self, budget: usize) -> Result<()> {
        let r = &self.component_report().0;
        if r.watertight && r.components == 1 && self.single_volume(budget)? > 0. {
            return Ok(());
        }
        if let Some(s) = self
            .shell_report(budget)?
            .into_iter()
            .find(|s| !s.orientation_ok)
        {
            return Err(format!(
                "wrong shell orientation at face {} depth {}, inspect nested surfaces",
                s.first_face, s.depth
            ));
        }
        Ok(())
    }
    /// Precondition: p is off the surface. Cavity shells count by parity.
    pub fn contains_off_surface(&self, p: Point) -> bool {
        (0..self.triangles.len())
            .filter(|&i| predicate::ray_crossing(p, self.triangle_points(i)))
            .count()
            % 2
            == 1
    }
    pub fn select_faces(&self, faces: impl IntoIterator<Item = (usize, bool)>) -> Result<Self> {
        let mut map = vec![None; self.positions.len()];
        let mut pts = vec![];
        let mut tris = vec![];
        let mut labels = vec![];
        for (id, reverse) in faces {
            let Some(t) = self.triangles.get(id) else {
                return Err("unknown face id".into());
            };
            if tris.len() >= MAX_TRIANGLES {
                return Err("face selection exceeds budget".into());
            }
            let mut f = t.map(|v| {
                *map[v as usize].get_or_insert_with(|| {
                    pts.push(self.positions[v as usize]);
                    (pts.len() - 1) as u32
                })
            });
            if reverse {
                f.swap(1, 2)
            }
            tris.push(f);
            if let Some(src) = self.labels() {
                labels.push(src[id].clone());
            }
        }
        let m = Self::new(pts, tris)?;
        if self.labels.is_some() {
            m.with_labels(labels)
        } else {
            Ok(m)
        }
    }
}
