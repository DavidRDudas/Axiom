//! Translating housing masses are explicit coordinates, avoiding division
//! by the dynamic compliance near its pole.
use super::{Bearing, PI, Support, band::Pencil, dof};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Housing {
    pub bare_hz: f64,
    pub radial_pole_hz: Option<f64>,
    pub transverse_pole_hz: Option<f64>,
}

impl Housing {
    pub(super) fn new(b: &Bearing, out: &Support, m: f64) -> Self {
        let hz = |k: f64| ((b.stiffness_n_mm + k) * 1000. / m).sqrt() / (2. * PI);
        Self {
            bare_hz: hz(0.),
            radial_pole_hz: out.contact.map(|p| hz(p.radial_n_mm)),
            transverse_pole_hz: out.contact.map(|p| hz(p.transverse_n_mm)),
        }
    }
}
pub(super) fn expand(
    mut p: Pencil,
    nodes: &[f64],
    seats: &[Bearing; 2],
    reports: &[Support; 2],
) -> Pencil {
    let axes = if p.coupled { 2 } else { 1 };
    let mut extra = vec![];
    for (seat, out) in seats.iter().zip(reports) {
        let Some(mass) = seat.housing_kg else {
            continue;
        };
        let i = dof(nodes, seat.at_mm) * axes;
        if let Some(patch) = out.contact {
            // Insert two housing translations after this beam node.
            extra.push((i, seat.stiffness_n_mm, mass, patch, out));
        } else {
            for j in i..i + axes {
                p.mass.add(j, j, mass);
            }
        }
    }
    if extra.is_empty() {
        return p;
    }
    let map = |i: usize| i + 2 * extra.iter().filter(|(j, ..)| *j + 4 <= i).count();
    let mut q = Pencil::new(4 * nodes.len() + 2 * extra.len(), true);
    for (i, j, k) in p.k.entries(8) {
        // The band includes structural zeros across two element boundaries.
        // With adjacent seats those slots can straddle *both* extra pairs.
        if i / 4 > j / 4 + 1 {
            debug_assert!(k == 0. && p.mass.get(i, j) == 0. && p.gyro.get(i, j) == 0.);
            continue;
        }
        let (a, b) = (map(i), map(j));
        q.k.add(a, b, k);
        q.mass.add(a, b, p.mass.get(i, j));
        q.gyro.add(a, b, p.gyro.get(i, j));
    }
    for &(i, k, m, patch, out) in &extra {
        for (axis, (rate, series)) in [
            (patch.radial_n_mm, out.radial_n_mm),
            (patch.transverse_n_mm, out.transverse_n_mm),
        ]
        .into_iter()
        .enumerate()
        {
            let shaft = map(i) + axis;
            let housing = shaft + 4;
            q.k.add(shaft, shaft, 1000. * (rate - series));
            q.k.add(housing, housing, 1000. * (k + rate));
            q.k.add(housing, shaft, -1000. * rate);
            q.mass.add(housing, housing, m);
        }
    }
    q
}
