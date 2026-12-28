//! External survey targets are independent of geometry being reconstructed.
//! Use a deterministic triple consensus, then a proper similarity least-squares fit.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Targets {
    pairs: Vec<Pair>,
    max_error_m: f64,
}
#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct Pair {
    scan_m: V,
    world_m: V,
}
#[derive(Debug, Serialize)]
pub struct Registration {
    pub automatic_matching: bool,
    pub uncorrected_rms_m: f64,
    pub scale: f64,
    pub rotation_columns: DMat3,
    pub translation_m: V,
    pub pairs: usize,
    pub inliers: usize,
    pub rms_m: f64,
    pub worst_inlier_m: f64,
    pub max_error_m: f64,
}
impl Registration {
    fn finish(&mut self, best: &[Pair], n: usize, automatic: bool) {
        self.automatic_matching = automatic;
        self.pairs = n;
        let rms = |sum: f64| (sum / best.len() as f64).sqrt();
        self.uncorrected_rms_m = rms(best
            .iter()
            .map(|p| p.scan_m.distance_squared(p.world_m))
            .sum());
        self.rms_m = rms(best.iter().map(|p| self.error(*p).powi(2)).sum());
        self.worst_inlier_m = best.iter().map(|p| self.error(*p)).fold(0., f64::max);
    }
    pub(super) fn point(&self, p: V) -> V {
        self.rotation_columns * p * self.scale + self.translation_m
    }
    fn error(&self, p: Pair) -> f64 {
        self.point(p.scan_m).distance(p.world_m)
    }
}

// Umeyama similarity from the two strongest right singular vectors of the
// cross covariance. Cross products complete both bases with positive parity.
fn solve(pairs: &[Pair], limit: f64) -> Option<Registration> {
    let count = pairs.len() as f64;
    let a = pairs.iter().map(|p| p.scan_m).sum::<V>() / count;
    let b = pairs.iter().map(|p| p.world_m).sum::<V>() / count;
    let mut norm = 0.;
    let mut cross = DMat3::ZERO;
    for p in pairs {
        let u = p.scan_m - a;
        let v = p.world_m - b;
        norm += u.length_squared();
        cross += DMat3::from_cols(u.x * v, u.y * v, u.z * v);
    }
    let [_, (m, y), (h, x)] = orientation::axes(cross.transpose() * cross);
    if h <= 0. || m < h * 1e-5 {
        return None;
    }
    let rx = (cross * x).try_normalize()?;
    let rz = rx.cross(cross * y).try_normalize()?;
    let rotation_columns =
        DMat3::from_cols(rx, rz.cross(rx), rz) * DMat3::from_cols(x, y, x.cross(y)).transpose();
    let scale = pairs
        .iter()
        .map(|p| (rotation_columns * (p.scan_m - a)).dot(p.world_m - b))
        .sum::<f64>()
        / norm;
    if !(0.01..=100.).contains(&scale) || (norm / count).sqrt() * scale < 10. * limit {
        return None;
    }
    Some(Registration {
        automatic_matching: false,
        uncorrected_rms_m: 0.,
        scale,
        rotation_columns,
        translation_m: b - rotation_columns * a * scale,
        pairs: pairs.len(),
        inliers: pairs.len(),
        rms_m: 0.,
        worst_inlier_m: 0.,
        max_error_m: limit,
    })
}
impl Targets {
    pub(super) fn register(mut self) -> Result<Registration> {
        let mut best = Vec::new();
        let mut cost = f64::INFINITY;
        let points = &mut self.pairs;
        let n = points.len();
        let t = self.max_error_m;
        if !(5..=24).contains(&n)
            || !(1e-9..=1.).contains(&t)
            || points
                .iter()
                .flat_map(|p| [p.scan_m, p.world_m])
                .any(|v| !v.is_finite() || v.abs().max_element() > 1e4)
        {
            return Err(
                "registration requires 5..24 bounded target pairs and max_error_m in [1e-9,1]"
                    .into(),
            );
        }
        points.sort_by(|a, b| order(&a.scan_m, &b.scan_m));
        for (i, a) in points.iter().enumerate() {
            if points[..i]
                .iter()
                .any(|b| a.scan_m == b.scan_m || a.world_m.distance(b.world_m) <= 2. * t)
            {
                return Err("duplicate or unresolved registration target".into());
            }
        }
        let consensus = |fit: &Registration| {
            points
                .iter()
                .copied()
                .filter(|p| fit.error(*p) <= t)
                .collect::<Vec<_>>()
        };
        for i in 0..n {
            for j in 0..i {
                for k in 0..j {
                    let Some(fit) = solve(&[points[k], points[j], points[i]], t) else {
                        continue;
                    };
                    let group = consensus(&fit);
                    if group.len() < best.len() {
                        continue;
                    }
                    let sum = group.iter().map(|p| fit.error(*p).powi(2)).sum::<f64>();
                    if group.len() > best.len() || sum < cost {
                        best = group;
                        cost = sum;
                    }
                }
            }
        }
        let fail = "inconsistent or ill-conditioned survey targets";
        for _ in 0..5 {
            if best.len() * 5 < 4 * n {
                return Err(fail.into());
            }
            let mut fit = solve(&best, t).ok_or(fail)?;
            let next = consensus(&fit);
            if next.len() == best.len() && best.iter().all(|p| fit.error(*p) <= t) {
                fit.finish(&best, n, false);
                return Ok(fit);
            }
            best = next;
        }
        Err("unstable registration consensus".into())
    }
}

// Optional automatic correspondence for two independent, unordered
// constellations. There is no nearest-neighbour search against object geometry.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Survey {
    Paired(Targets),
    Unpaired(Unpaired),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Unpaired {
    scan_m: Vec<V>,
    world_m: Vec<V>,
    max_error_m: f64,
}
impl Survey {
    pub(super) fn register(self) -> Result<Registration> {
        match self {
            Self::Paired(t) => t.register(),
            Self::Unpaired(t) => t.register(),
        }
    }
}
fn triples(n: usize, permutations: bool) -> Vec<[usize; 3]> {
    let mut result = Vec::new();
    for i in 0..n {
        for j in 0..i {
            for k in 0..j {
                result.push([k, j, i]);
                if permutations {
                    result.extend([[k, i, j], [i, j, k], [i, k, j], [j, i, k], [j, k, i]])
                }
            }
        }
    }
    result
}
fn sides(points: &[V], idx: [usize; 3]) -> V {
    let [a, b, c] = idx.map(|i| points[i]);
    V::new(a.distance(b), b.distance(c), a.distance(c))
}
impl Unpaired {
    fn matches(&self, fit: &Registration) -> Option<Vec<(usize, usize)>> {
        let mut taken = [false; 12];
        let mut hits = Vec::new();
        for (i, &v) in self.scan_m.iter().enumerate() {
            let p = fit.point(v);
            if let Some(j) = self
                .world_m
                .iter()
                .position(|w| p.distance(*w) <= self.max_error_m)
            {
                if taken[j] {
                    return None;
                }
                taken[j] = true;
                hits.push((i, j))
            }
        }
        Some(hits)
    }
    fn register(mut self) -> Result<Registration> {
        let n = self.scan_m.len();
        let t = self.max_error_m;
        if !(5..=12).contains(&n)
            || self.world_m.len() != n
            || !(1e-9..=1.).contains(&t)
            || self
                .scan_m
                .iter()
                .chain(&self.world_m)
                .any(|v| !v.is_finite() || v.abs().max_element() > 1e4)
        {
            return Err("need equal sets of 5..12 bounded registration targets".into());
        }
        self.scan_m.sort_by(order);
        self.world_m.sort_by(order);
        for i in 0..n {
            if self.scan_m[..i].contains(&self.scan_m[i])
                || self.world_m[..i]
                    .iter()
                    .any(|p| p.distance(self.world_m[i]) <= 2. * t)
            {
                return Err("duplicate or unresolved registration target".into());
            }
        }
        let mut tested = 0;
        let mut best = Vec::new();
        let mut ambiguous = false;
        let targets: Vec<_> = triples(n, true)
            .into_iter()
            .map(|w| (w, sides(&self.world_m, w)))
            .collect();
        let pair = |i: usize, j: usize| Pair {
            scan_m: self.scan_m[i],
            world_m: self.world_m[j],
        };
        for s in triples(n, false) {
            let lengths = sides(&self.scan_m, s);
            for &(w, world) in &targets {
                let scale = world.max_element() / lengths.max_element();
                if (world - lengths * scale).abs().max_element() > 4. * t {
                    continue;
                }
                tested += 1;
                if tested > 4096 {
                    return Err("registration triangle budget exhausted".into());
                }
                let pairs = [0, 1, 2].map(|i| pair(s[i], w[i]));
                let Some(fit) = solve(&pairs, t) else {
                    continue;
                };
                let Some(group) = self.matches(&fit) else {
                    continue;
                };
                if group.len() > best.len() {
                    best = group;
                    ambiguous = false;
                } else if group.len() == best.len() && group != best {
                    ambiguous = true;
                }
            }
        }
        if best.len() * 5 < 4 * n {
            return Err("insufficient matching registration targets".into());
        }
        if ambiguous {
            return Err("ambiguous target symmetry, supply explicit pairs".into());
        }
        let pairs: Vec<_> = best.iter().map(|&(i, j)| pair(i, j)).collect();
        let mut fit = solve(&pairs, t).ok_or("ill-conditioned registration")?;
        if self.matches(&fit).as_ref() != Some(&best) {
            return Err("unstable target assignment".into());
        }
        fit.finish(&pairs, n, true);
        Ok(fit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn target(p: V) -> V {
        DMat3::from_rotation_z(0.6) * p * 1.2 + V::new(-1., 0.5, 0.3)
    }
    #[test]
    fn unordered_targets_need_one_consistent_assignment() {
        let fit = |v: Vec<V>| {
            Unpaired {
                world_m: v.iter().rev().copied().map(target).collect(),
                scan_m: v,
                max_error_m: 0.0001,
            }
            .register()
        };
        let a = fit(vec![V::ZERO, V::X, V::Y * 2., V::Z * 3., V::ONE * 0.7]).unwrap();
        assert!(a.automatic_matching && a.rms_m < 1e-12 && a.uncorrected_rms_m > 0.5);
        assert!(
            fit(vec![V::X, V::Y, V::Z, -V::X, -V::Y, -V::Z])
                .unwrap_err()
                .contains("ambiguous")
        );
    }
    #[test]
    fn registration_rejects_outliers_without_biasing_pose() {
        let mut pairs: Vec<_> = [V::X, V::Y, V::Z, V::ZERO, V::ONE, -V::X]
            .into_iter()
            .map(|v| Pair {
                scan_m: v,
                world_m: target(v),
            })
            .collect();
        pairs[2].world_m.x += 0.8;
        let solve = |pairs| {
            Targets {
                pairs,
                max_error_m: 1e-4,
            }
            .register()
        };
        let fit = solve(pairs.clone()).unwrap();
        assert_eq!(fit.inliers, 5);
        assert!((fit.scale - 1.2).abs() < 1e-12);
        assert!(fit.point(V::Y).distance(target(V::Y)) < 1e-12);
        pairs.reverse();
        assert_eq!(
            solve(pairs.clone()).unwrap().rotation_columns,
            fit.rotation_columns
        );
        pairs[1].world_m.z += 0.6;
        assert!(solve(pairs).is_err());
    }
    #[test]
    fn line_is_not_a_pose_and_a_reflection_is_not_a_rotation() {
        for dir in [
            [V::ZERO, V::X, 2. * V::X, 3. * V::X, 4. * V::X, 5. * V::X],
            [V::X, V::Y, V::Z, -V::X, -V::Y, -V::Z],
        ] {
            let pairs = dir
                .into_iter()
                .map(|p| Pair {
                    scan_m: p,
                    world_m: -p,
                })
                .collect();
            assert!(
                Targets {
                    pairs,
                    max_error_m: 1e-4
                }
                .register()
                .is_err()
            );
        }
    }
}
