//! Free rigid spheres in common uniform gravity. Frictionless impulses preserve spin.
use super::*;
use serde::Serialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flight {
    pub name: String,
    pub gravity: [f64; 3],
    pub hz: u32,
    pub steps: usize,
    pub restitution: f64,
    pub spheres: Vec<Sphere>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sphere {
    pub part: String,
    pub mass_kg: f64,
    pub velocity_m_s: [f64; 3],
    pub spin_deg_s: [f64; 3],
}
struct State {
    rest: V,
    pos: V,
    vel: V,
    radius: f64,
    mass: f64,
    spin: f64,
}
#[derive(Serialize)]
pub struct Collision {
    pub time_s: f64,
    pub parts: [String; 2],
    pub normal: V,
    pub impulse_ns: f64,
}
#[derive(Serialize)]
pub struct FlightReport {
    pub radii_m: Vec<f64>,
    pub initial_energy_j: f64,
    pub final_energy_j: f64,
    pub final_velocities_m_s: Vec<V>,
    pub events: Vec<Collision>,
}
fn impact(a: &State, b: &State) -> Option<f64> {
    let p = b.pos - a.pos;
    let v = b.vel - a.vel;
    let c = p.length_squared() - (a.radius + b.radius).powi(2);
    let h = p.dot(v);
    let d = h * h - c * v.length_squared();
    if h >= 0. || d <= 0. {
        return None;
    }
    Some(c.max(0.) / (-h + d.sqrt()))
}
fn advance(states: &mut [State], dt: f64, g: V) {
    for s in states {
        s.pos += dt * (s.vel + 0.5 * dt * g);
        s.vel += dt * g;
    }
}
fn record(clip: &mut Clip, states: &[State], t: f64) -> Result<()> {
    let last = clip.tracks[0].keys.last().unwrap()[0];
    if t as f32 <= last as f32 {
        return Err("free-body keys coincide at f32 precision".into());
    }
    if clip.tracks[0].keys.len() >= 16384 / clip.tracks.len() {
        return Err("too many free-body keys".into());
    }
    for (s, tracks) in states.iter().zip(clip.tracks.as_chunks_mut::<4>().0) {
        for (i, q) in (s.pos - s.rest)
            .extend(t * s.spin)
            .to_array()
            .into_iter()
            .enumerate()
        {
            tracks[i].keys.push([t, q]);
        }
    }
    Ok(())
}
impl Flight {
    pub fn bake(&self, parts: &[Part], mut budget: usize) -> Result<(Clip, FlightReport)> {
        let g = V::from(self.gravity);
        if !(1..=10000).contains(&self.hz)
            || !(1..=32).contains(&self.spheres.len())
            || !(1..=4095).contains(&self.steps)
            || (self.steps + 1) * self.spheres.len() * 4 > 16384
            || !g.is_finite()
            || g.abs().max_element() > 1e5
            || !(0.0..=1.).contains(&self.restitution)
        {
            return Err("invalid flight settings, maximum 32 spheres and 16384 keys".into());
        }
        let mut states = vec![];
        let mut clip = Clip {
            linkages: vec![],
            name: self.name.clone(),
            tracks: vec![],
            skins: vec![],
        };
        for (i, b) in self.spheres.iter().enumerate() {
            let mesh = &parts
                .iter()
                .find(|p| p.name == b.part)
                .ok_or_else(|| format!("unknown sphere part '{}'", b.part))?
                .mesh;
            let bounds = mesh.bounds().ok_or("empty sphere proxy")?;
            let rest = (bounds.min + bounds.max) * 0.5;
            let radius = mesh
                .positions()
                .iter()
                .map(|p| p.distance(rest))
                .fold(0., f64::max);
            let spin = V::from(b.spin_deg_s);
            let vel = V::from(b.velocity_m_s);
            if !(1e-9..=1e9).contains(&b.mass_kg)
                || !vel.is_finite()
                || vel.length() > 1e6
                || !spin.is_finite()
                || spin.length() > 1e6
                || !(1e-8..=1e5).contains(&radius)
                || rest.abs().max_element() > 1e5
            {
                return Err("invalid mass, speed or sphere scale".into());
            }
            let mut parent = None;
            for (k, axis) in [V::X, V::Y, V::Z, spin.try_normalize().unwrap_or(V::Y)]
                .into_iter()
                .enumerate()
            {
                let name = format!("flight_{i}_{k}");
                clip.tracks.push(Track {
                    name: name.clone(),
                    parent,
                    pivot_part: b.part.clone(),
                    members: if k == 3 { vec![b.part.clone()] } else { vec![] },
                    axis: axis.into(),
                    kind: if k == 3 { Kind::Hinge } else { Kind::Slider },
                    limits: None,
                    keys: vec![[0., 0.]],
                });
                parent = Some(name);
            }
            states.push(State {
                rest,
                pos: rest,
                vel,
                radius,
                mass: b.mass_kg,
                spin: spin.length(),
            });
        }
        for (i, a) in states.iter().enumerate() {
            if states[..i]
                .iter()
                .any(|b| a.pos.distance(b.pos) <= a.radius + b.radius)
            {
                return Err("free sphere proxies must start separated".into());
            }
        }
        let energy = |s: &[State]| {
            s.iter()
                .map(|a| {
                    a.mass
                        * (0.5 * a.vel.length_squared() - g.dot(a.pos)
                            + 0.2 * (a.radius * a.spin.to_radians()).powi(2))
                })
                .sum::<f64>()
        };
        let initial = energy(&states);
        let mut events = vec![];
        let mut t = 0.;
        for n in 1..=self.steps {
            let end = n as f64 / self.hz as f64;
            while t < end {
                budget = budget
                    .checked_sub(states.len() * states.len())
                    .ok_or("sphere sweep budget exceeded")?;
                let mut first = None;
                let mut dt = end - t;
                for (i, a) in states.iter().enumerate() {
                    for (j, b) in states[..i].iter().enumerate() {
                        if let Some(h) = impact(a, b)
                            && h <= dt
                            && (first.is_none() || h < dt)
                        {
                            dt = h;
                            first = Some((j, i));
                        }
                    }
                }
                advance(&mut states, dt, g);
                if first.is_none() {
                    t = end;
                    break;
                }
                t = (t + dt).min(end);
                let (i, j) = first.unwrap();
                let (left, right) = states.split_at_mut(j);
                let (a, b) = (&mut left[i], &mut right[0]);
                let normal = (b.pos - a.pos)
                    .try_normalize()
                    .ok_or("degenerate sphere contact")?;
                let impulse = -(1. + self.restitution) * normal.dot(b.vel - a.vel)
                    / (1. / a.mass + 1. / b.mass);
                if events.len() >= 1024 || !impulse.is_finite() || impulse <= 0. {
                    return Err("degenerate impact or exceeded 1024 events".into());
                }
                a.vel -= normal * (impulse / a.mass);
                b.vel += normal * (impulse / b.mass);
                events.push(Collision {
                    time_s: t,
                    parts: [self.spheres[i].part.clone(), self.spheres[j].part.clone()],
                    normal,
                    impulse_ns: impulse,
                });
                if (t as f32) < end as f32
                    && t as f32 > clip.tracks[0].keys.last().unwrap()[0] as f32
                {
                    record(&mut clip, &states, t)?;
                }
            }
            record(&mut clip, &states, end)?;
        }
        clip.bind(parts)?;
        Ok((
            clip,
            FlightReport {
                radii_m: states.iter().map(|s| s.radius).collect(),
                initial_energy_j: initial,
                final_energy_j: energy(&states),
                final_velocities_m_s: states.iter().map(|s| s.vel).collect(),
                events,
            },
        ))
    }
}
