//! Dimensionless steady Reynolds equation. Periodic circumferential flux,
//! open ends and a nonnegative pressure with fixed groove nodes.
use super::{Budget, PI, Pair, Result};

pub(super) struct Mesh {
    normals: Vec<[f64; 2]>,
    nz: usize,
    angular: f64,
    axial: f64,
    pub area: f64,
}

#[derive(Clone, Copy, Default)]
struct Row {
    // Conductances and their eccentricity derivatives at the four faces.
    near: [usize; 4],
    a: [f64; 4],
    da: [[f64; 2]; 4],
    inv: f64,
    normal: [f64; 2],
}

pub(super) struct Field {
    pub force: [f64; 2],
    pub stiffness: Pair,
    pub damping: Pair,
    pub peak: f64,
    pub loss: f64,
    pub defect: f64,
    pub active: usize,
}

impl Mesh {
    pub fn new(n: usize, radius: f64, length: f64, angle: f64) -> Self {
        let nz = n / 4;
        let step = 2. * PI / n as f64;
        let normals = (0..n)
            .map(|i| {
                let (s, c) = (angle + step * i as f64).sin_cos();
                [c, s]
            })
            .collect();
        Self {
            normals,
            nz,
            angular: 1. / step.powi(2),
            axial: (radius * nz as f64 / length).powi(2),
            area: radius * length * step / nz as f64,
        }
    }

    fn rows(&self, u: [f64; 2]) -> Vec<Row> {
        let m = self.nz + 1;
        let n = self.normals.len();
        let mut rows = vec![Row::default(); n * m];
        for (i, &normal) in self.normals.iter().enumerate() {
            let next = (i + 1) % n;
            let prev = (i + n - 1) % n;
            let mut row = Row {
                normal,
                ..Row::default()
            };
            for (k, j) in [prev, next, i, i].into_iter().enumerate() {
                let v = self.normals[j];
                let a = (normal[0] + v[0]) * 0.5;
                let b = (normal[1] + v[1]) * 0.5;
                let h = 1. - a * u[0] - b * u[1];
                let scale = if k < 2 { self.angular } else { self.axial };
                row.a[k] = scale * h * h * h;
                row.da[k] = [-3. * scale * h * h * a, -3. * scale * h * h * b];
            }
            row.inv = 1. / row.a.iter().sum::<f64>();
            for z in 1..self.nz {
                let k = i * m + z;
                row.near = [prev * m + z, next * m + z, k - 1, k + 1];
                rows[k] = row;
            }
        }
        rows
    }

    pub fn solve(&self, u: [f64; 2], feed: Option<f64>, work: &mut Budget) -> Result<Field> {
        let rows = self.rows(u);
        let mut p = vec![0.; rows.len()];
        let mut rhs = vec![0.; rows.len()];
        let mut free = Vec::with_capacity(rows.len());
        for (i, r) in rows.iter().enumerate() {
            if r.inv == 0. {
                continue;
            }
            if let Some(pressure) = feed
                && (self.nz / 4..=3 * self.nz / 4).contains(&i)
            {
                // Column zero is aligned with the supply groove.
                p[i] = pressure;
            } else {
                rhs[i] = u[1] * r.normal[0] - u[0] * r.normal[1];
                free.push(i);
            }
        }
        let relax = 2. / (1. + (PI / self.nz as f64).sin());
        let defect = iterate(&rows, &free, &rhs, &mut p, true, relax, work)?;
        let mut force = [0.; 2];
        let mut peak = 0_f64;
        let mut loss = 0.;
        for (i, r) in rows.iter().enumerate() {
            if r.inv == 0. {
                continue;
            }
            peak = peak.max(p[i]);
            force[0] += p[i] * r.normal[0];
            force[1] += p[i] * r.normal[1];
            for k in 0..4 {
                let j = r.near[k];
                let weight = if rows[j].inv == 0. { 1. } else { 0.5 };
                loss += weight * r.a[k] * (p[i] - p[j]).powi(2);
            }
        }
        // On a fixed active set the pressure operator is symmetric. Two
        // adjoints give all eight load derivatives. Groove pressures and
        // the cavitated nodes have zero incremental pressure.
        free.retain(|&i| p[i] > 0.);
        let mut stiffness = [[0.; 2]; 2];
        let mut damping = [[0.; 2]; 2];
        for axis in 0..2 {
            for &i in &free {
                rhs[i] = rows[i].normal[axis]
            }
            let mut adj = vec![0.; rows.len()];
            iterate(&rows, &free, &rhs, &mut adj, false, relax, work)?;
            for &i in &free {
                let r = &rows[i];
                let mut b = [-r.normal[1], r.normal[0]];
                for k in 0..4 {
                    let jump = p[i] - p[r.near[k]];
                    b[0] -= r.da[k][0] * jump;
                    b[1] -= r.da[k][1] * jump;
                }
                for (j, x) in b.into_iter().enumerate() {
                    stiffness[axis][j] += adj[i] * x;
                    damping[axis][j] += 2. * adj[i] * r.normal[j];
                }
            }
        }
        Ok(Field {
            force,
            stiffness,
            damping,
            peak,
            loss,
            defect,
            active: free.len(),
        })
    }
}

fn iterate(
    rows: &[Row],
    free: &[usize],
    rhs: &[f64],
    p: &mut [f64],
    clip: bool,
    relax: f64,
    work: &mut Budget,
) -> Result<f64> {
    let local = |p: &[f64], i: usize| {
        let r = &rows[i];
        let [l, h, d, u] = r.near;
        (rhs[i] + r.a[0] * p[l] + r.a[1] * p[h] + r.a[2] * p[d] + r.a[3] * p[u]) * r.inv
    };
    for _ in 0..2400 {
        work.spend(free.len())?;
        let mut change = 0_f64;
        let mut scale = 0_f64;
        for &i in free {
            let trial = p[i] + relax * (local(p, i) - p[i]);
            let x = if clip { trial.max(0.) } else { trial };
            change = change.max((x - p[i]).abs());
            scale = scale.max(x.abs());
            p[i] = x;
        }
        if change <= 1e-10 * scale.max(1e-15) {
            let mut residual = 0_f64;
            for &i in free {
                let x = local(p, i);
                let v = if clip { x.max(0.) } else { x };
                residual = residual.max((v - p[i]).abs());
            }
            let relative = residual / scale.max(1e-15);
            if relative <= 1e-10 {
                return Ok(relative);
            }
        }
    }
    Err("film pressure or adjoint failed to converge in 2400 sweeps".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concentric_harmonic_and_zero_velocity() {
        let mesh = Mesh::new(32, 0.01, 0.02, 0.);
        let mut w = Budget::default();
        let p = mesh.solve([0., 0.], None, &mut w).unwrap();
        assert_eq!(p.force, [0., 0.]);
        let p = mesh.solve([0., 0.], Some(1.), &mut w).unwrap();
        assert!(p.force[0] > 0. && p.force[1].abs() < 1e-7);
        assert_eq!(p.peak, 1.);
        assert!(p.loss > 0.);
    }

    #[test]
    fn derivatives_include_flux_variation() {
        let grid = Mesh::new(32, 0.01, 0.015, 0.21);
        for feed in [None, Some(0.1)] {
            let mut w = Budget::default();
            let x = [0.46, 0.37];
            let p = grid.solve(x, feed, &mut w).unwrap();
            for j in 0..2 {
                let mut a = x;
                let mut b = x;
                a[j] += 1e-6;
                b[j] -= 1e-6;
                let plus = grid.solve(a, feed, &mut w).unwrap();
                let minus = grid.solve(b, feed, &mut w).unwrap();
                for i in 0..2 {
                    let diff = (plus.force[i] - minus.force[i]) / 2e-6;
                    assert!((diff - p.stiffness[i][j]).abs() < 1e-5 * diff.abs().max(1.));
                }
            }
        }
        assert!(
            grid.solve(
                [0.1, 0.2],
                None,
                &mut Budget {
                    updates: super::super::LIMIT
                }
            )
            .is_err()
        );
    }
}
