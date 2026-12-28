//! Rigid bodies on world hinges or guides, including rack-driven hinges.
//! The generalized coordinate is in SI units internally, clips use degrees and metres.
use super::*;
use serde::Serialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Simulation {
    pub name: String,
    pub hz: u32,
    pub steps: usize,
    pub gravity: [f64; 3],
    pub bodies: Vec<Body>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    pub name: String,
    pub kind: Kind,
    pub members: Vec<String>,
    pub pivot_part: String,
    pub axis: [f64; 3],
    pub mass_kg: f64,
    pub initial: f64,
    pub velocity: f64,
    pub limits: Option<[f64; 2]>,
    #[serde(default)]
    pub obstacles: Vec<String>,
    #[serde(default)]
    pub restitution: f64,
    #[serde(default)]
    pub spring: f64,
    #[serde(default)]
    pub equilibrium: f64,
    #[serde(default)]
    pub damping: f64,
    #[serde(default)]
    pub drive: f64,
    /// Signed hinge degrees per millimetre of body zero's slider displacement.
    pub rack_deg_per_mm: Option<f64>,
    #[serde(default)]
    pub rack_backlash_deg: f64,
    pub shaft_fit: Option<mechanics::ShaftFit>,
}
#[derive(Serialize)]
pub struct Impact {
    pub time_s: f64,
    pub position: f64,
    pub incoming: f64,
    pub outgoing: f64,
    pub obstacle: Option<String>,
}
#[derive(Serialize)]
pub struct BodyReport {
    pub name: String,
    pub kind: Kind,
    pub mass_kg: f64,
    pub center_relative_m: V,
    pub pivot_inertia_kg_m2: f64,
    pub effective_limits: Option<[f64; 2]>,
    pub initial_energy_j: f64,
    pub final_energy_j: f64,
    pub peak_energy_change_j: f64,
    pub small_angle_period_s: Option<f64>,
    pub measured_period_s: Option<f64>,
    pub final_velocity: f64,
    pub impacts: Vec<Impact>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rack_deg_per_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reflected_mass_kg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rack_backlash_deg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shaft_fit: Option<mechanics::FitReport>,
}

// Signed tetrahedra relative to the pivot. Integrate r and |r_perpendicular|²
// using barycentric first and second moments. Members add at the same density.
fn mass_properties(parts: &[Part], j: &Joint, mass: f64) -> Result<(V, f64)> {
    let (mut volume, mut moment, mut second) = (0., V::ZERO, 0.);
    let radial = |v: V| j.axis.cross(v).length_squared();
    for name in &j.members {
        let m = &parts
            .iter()
            .find(|p| p.name == *name)
            .ok_or("missing body part")?
            .mesh;
        if !m.inspect().passes_basic_checks {
            return Err(format!("invalid mass solid '{name}'"));
        }
        m.check_intersections()?;
        for tri in m.triangles() {
            let [a, b, c] = tri.map(|i| m.positions()[i as usize] - j.origin);
            let w = a.dot(b.cross(c)) / 6.;
            volume += w;
            moment += w * (a + b + c) * 0.25;
            second += w * (radial(a) + radial(b) + radial(c) + radial(a + b + c)) / 20.;
        }
    }
    let center = moment / volume;
    let inertia = mass * second / volume;
    if volume <= 0.
        || !center.is_finite()
        || !inertia.is_finite()
        || inertia <= mass * radial(center)
    {
        return Err("unstable body inertia, check scale, winding and pivot".into());
    }
    Ok((center, inertia))
}
impl Simulation {
    pub fn bake(&self, parts: &[Part], budget: usize) -> Result<(Clip, Vec<BodyReport>)> {
        let g = V::from(self.gravity);
        if !(1..=10000).contains(&self.hz)
            || !(1..=128).contains(&self.bodies.len())
            || !(1..=16383).contains(&self.steps)
            || (self.steps + 1) * self.bodies.len() > 16384
            || !g.is_finite()
            || g.abs().max_element() > 1e5
        {
            return Err(
                "expected 1..10000 Hz, finite gravity, 1..128 bodies and at most 16384 baked keys"
                    .into(),
            );
        }
        let duration = self.steps as f64 / self.hz as f64;
        let mut clip = Clip {
            linkages: vec![],
            name: self.name.clone(),
            skins: vec![],
            tracks: self
                .bodies
                .iter()
                .map(|b| Track {
                    name: b.name.clone(),
                    kind: b.kind,
                    parent: None,
                    pivot_part: b.pivot_part.clone(),
                    members: b.members.clone(),
                    axis: b.axis,
                    limits: b.limits,
                    keys: vec![[0., b.initial], [duration, b.initial]],
                })
                .collect(),
        };
        if self.steps * self.bodies.len() > budget {
            return Err("simulation budget exceeded".into());
        }
        let bound = clip.bind(parts)?;
        // Eliminate each ideal follower angle theta=k*x. Its rotational
        // kinetic energy contributes I*k² to the rack's effective mass.
        let mut reflected = 0.;
        let mut properties = Vec::with_capacity(self.bodies.len());
        let driver = &self.bodies[0];
        for (i, b) in self.bodies.iter().enumerate() {
            let joint = &bound.joints[i];
            if !(1e-9..=1e9).contains(&b.mass_kg)
                || !(0.0..=1.).contains(&b.restitution)
                || b.spring < 0.
                || b.damping < 0.
                || [b.drive, b.velocity, b.spring, b.damping, b.equilibrium]
                    .iter()
                    .any(|x| !x.is_finite() || x.abs() > 1e10)
                || b.limits
                    .is_some_and(|[a, z]| a >= z || a.abs().max(z.abs()) > 1e7)
                || b.obstacles.len() > 32
            {
                return Err(format!(
                    "invalid physical coefficients or limits on '{}'",
                    b.name
                ));
            }
            if !(0.0..=180.).contains(&b.rack_backlash_deg)
                || (b.rack_backlash_deg > 0. && b.rack_deg_per_mm.is_none())
            {
                return Err("expected rack_backlash_deg in [0,180] on a rack follower".into());
            }
            let property = mass_properties(parts, joint, b.mass_kg)?;
            let fit = b
                .shaft_fit
                .as_ref()
                .map(|f| f.check(parts, joint, &b.pivot_part))
                .transpose()?;
            if let Some(ratio) = b.rack_deg_per_mm {
                if i == 0
                    || driver.kind != Kind::Slider
                    || driver.initial != 0.
                    || b.kind != Kind::Hinge
                    || !(1e-6..=360.).contains(&ratio.abs())
                    || b.initial != 0.
                    || b.velocity != 0.
                    || b.limits.is_some()
                    || !b.obstacles.is_empty()
                    || b.spring != 0.
                    || b.equilibrium != 0.
                    || b.damping != 0.
                    || b.drive != 0.
                    || b.restitution != 0.
                    || g.cross(joint.axis) != V::ZERO
                {
                    return Err(format!(
                        "invalid rack follower '{}': use a passive unlimited hinge parallel to gravity with zero initial settings, driven by the first slider from zero",
                        b.name
                    ));
                }
                // Play is a one-way kinematic follower. Do not assign the
                // rotor's inertia to the driver while it is disconnected.
                if b.rack_backlash_deg == 0. {
                    reflected += property.1 * (ratio.to_radians() * 1000.).powi(2);
                }
            }
            properties.push((property, fit));
        }
        if !reflected.is_finite() {
            return Err("nonfinite reflected rack inertia".into());
        }
        let mut driver_peak_v2 = 0f64;
        let mut reports: Vec<BodyReport> = vec![];
        let mut remaining = budget;
        for (i, (b, (property, fit))) in self.bodies.iter().zip(properties).enumerate() {
            remaining = remaining
                .checked_sub(self.steps)
                .ok_or("simulation budget exceeded")?;
            let joint = &bound.joints[i];
            let (center, inertia) = property;
            if let Some(ratio) = b.rack_deg_per_mm {
                let k = ratio * 1000.;
                let driver_keys = &clip.tracks[0].keys;
                let play = b.rack_backlash_deg > 0.;
                let keys = if play {
                    mechanics::follow(driver_keys, k, b.rack_backlash_deg)?
                } else {
                    driver_keys.iter().map(|&[time, x]| [time, x * k]).collect()
                };
                remaining = remaining
                    .checked_sub(keys.len() - 1 - self.steps)
                    .ok_or("simulation budget exceeded")?;
                let (speed, energy) = if play {
                    let mut velocities = keys
                        .windows(2)
                        .map(|w| (w[1][1] - w[0][1]) / (w[1][0] - w[0][0]));
                    let initial = velocities.next().ok_or("empty rack trace")?;
                    let kinetic = |v: f64| 0.5 * inertia * v.to_radians().powi(2);
                    let (mut speed, mut peak) = (initial, 0f64);
                    for v in velocities {
                        peak = peak.max((kinetic(v) - kinetic(initial)).abs());
                        speed = v;
                    }
                    (speed, [kinetic(initial), kinetic(speed), peak])
                } else {
                    let multiplier = 0.5 * inertia * k.to_radians().powi(2);
                    let speed = reports[0].final_velocity;
                    (
                        speed * k,
                        [
                            driver.velocity.powi(2) * multiplier,
                            speed.powi(2) * multiplier,
                            driver_peak_v2 * multiplier,
                        ],
                    )
                };
                clip.tracks[i].keys = keys;
                if !energy.iter().all(|e| e.is_finite()) {
                    return Err("nonfinite rack energy".into());
                }
                reports.push(BodyReport {
                    name: b.name.clone(),
                    kind: b.kind,
                    mass_kg: b.mass_kg,
                    center_relative_m: center,
                    pivot_inertia_kg_m2: inertia,
                    effective_limits: None,
                    initial_energy_j: energy[0],
                    final_energy_j: energy[1],
                    peak_energy_change_j: energy[2],
                    small_angle_period_s: None,
                    measured_period_s: None,
                    final_velocity: speed,
                    impacts: vec![],
                    rack_deg_per_mm: Some(ratio),
                    reflected_mass_kg: None,
                    rack_backlash_deg: play.then_some(b.rack_backlash_deg),
                    shaft_fit: fit,
                });
                continue;
            }
            let t = &mut clip.tracks[i];
            let mut stops = [None, None];
            if !b.obstacles.is_empty() {
                let mut limits = b.limits.ok_or("obstacles need finite slider limits")?;
                if b.kind != Kind::Slider {
                    return Err("mesh stops require a slider".into());
                }
                for (k, limit) in limits.iter_mut().enumerate() {
                    let mut probe = t.clone();
                    probe.keys = vec![[0., b.initial], [1., *limit]];
                    let path = Clip {
                        linkages: vec![],
                        name: "Sweep".into(),
                        tracks: vec![probe],
                        skins: vec![],
                    }
                    .bind(parts)?;
                    let extent = *limit - b.initial;
                    for other in &b.obstacles {
                        if self.bodies.iter().any(|x| x.members.contains(other)) {
                            return Err("slider obstacles must be stationary".into());
                        }
                        for member in &b.members {
                            let s = path.sweep(member, other, 0., 1., remaining)?;
                            remaining -= s.work;
                            if s.initial_overlap_or_touch {
                                return Err("slider starts in contact with obstacle".into());
                            }
                            if let Some(u) = s.first_contact_s {
                                let hit = b.initial + extent * u;
                                if (hit - b.initial).abs() <= (*limit - b.initial).abs() {
                                    *limit = hit;
                                    stops[k] = Some(other.clone());
                                }
                            }
                        }
                    }
                }
                if limits[0] >= limits[1] {
                    return Err("no free slider travel".into());
                }
                t.limits = Some(limits);
            }
            let unit = if b.kind == Kind::Hinge {
                std::f64::consts::PI / 180.
            } else {
                1.
            };
            let own_mass = if b.kind == Kind::Hinge {
                inertia
            } else {
                b.mass_kg
            };
            let m = own_mass + if i == 0 { reflected } else { 0. };
            let rest = b.equilibrium * unit;
            let arm = |x: f64| Rotation::from_axis_angle(joint.axis, x) * center;
            let gravity = |x: f64| {
                b.mass_kg
                    * g.dot(match b.kind {
                        Kind::Hinge => joint.axis.cross(arm(x)),
                        Kind::Slider => joint.axis,
                    })
            };
            let accel = |x: f64| (gravity(x) + b.drive - b.spring * (x - rest)) / m;
            let energy = |x: f64, v: f64| {
                let d = match b.kind {
                    Kind::Hinge => arm(x) - center,
                    Kind::Slider => joint.axis * x,
                };
                0.5 * (own_mass * v * v + b.spring * (x - rest).powi(2))
                    - b.mass_kg * g.dot(d)
                    - b.drive * x
            };
            let curvature = b.spring
                + if b.kind == Kind::Hinge {
                    b.mass_kg * g.dot(center - joint.axis * joint.axis.dot(center))
                } else {
                    0.
                };
            let small = (curvature > 0.
                && (gravity(0.) + b.drive + b.spring * rest).abs() <= 1e-10 * curvature
                && b.damping == 0.)
                .then(|| std::f64::consts::TAU * (m / curvature).sqrt());
            let dt = 1. / self.hz as f64;
            let stiffness = b.spring
                + if b.kind == Kind::Hinge {
                    b.mass_kg * g.length() * joint.axis.cross(center).length()
                } else {
                    0.
                };
            if dt * dt * stiffness >= 4. * m {
                return Err("unstable integration step, increase hz".into());
            }
            let decay = (-0.5 * dt * b.damping / m).exp();
            let (mut x, mut v) = (b.initial * unit, b.velocity * unit);
            let initial = energy(x, v);
            let mut peak = 0f64;
            let mut crossings = vec![];
            let mut impacts = vec![];
            t.keys.truncate(1);
            for n in 0..self.steps {
                let start = n as f64 / self.hz as f64;
                let end = (n + 1) as f64 / self.hz as f64;
                let last = x;
                let initial_speed = v;
                v = v * decay + 0.5 * dt * accel(x);
                let mut left = dt;
                let mut resting = false;

                if let Some(limits) = t.limits {
                    for pass in 0..=16 {
                        if v == 0. || left <= 0. {
                            break;
                        }
                        let k = usize::from(v > 0.);
                        let wall = limits[k] * unit;
                        let travel = ((wall - x) / v).max(0.);
                        if travel > left {
                            break;
                        }
                        if pass == 16 || impacts.len() >= 4096 {
                            return Err("impact budget exceeded".into());
                        }
                        x = wall;
                        left -= travel;
                        let time = end - left;
                        let incoming = v;
                        v *= -b.restitution;
                        resting = travel == 0. && last == wall && initial_speed == 0.;
                        if resting {
                            v = 0.;
                            break;
                        }
                        impacts.push(Impact {
                            time_s: time,
                            position: limits[k],
                            incoming: incoming / unit,
                            outgoing: v / unit,
                            obstacle: stops[k].clone(),
                        });
                        if time as f32 > t.keys.last().unwrap()[0] as f32
                            && (time as f32) < end as f32
                        {
                            remaining = remaining
                                .checked_sub(1)
                                .ok_or("simulation budget exceeded")?;
                            t.keys.push([time, limits[k]]);
                        }
                    }
                }
                x += v * left;
                v = (v + 0.5 * dt * accel(x)) * decay;
                if let Some([lo, hi]) = t.limits
                    && (resting || (x <= lo * unit && v < 0.) || (x >= hi * unit && v > 0.))
                {
                    v = 0.
                }
                let e = energy(x, v);
                if !e.is_finite() {
                    return Err("nonfinite simulated energy".into());
                }
                peak = peak.max((e - initial).abs());
                if i == 0 && reflected > 0. {
                    driver_peak_v2 = driver_peak_v2.max((v * v - b.velocity * b.velocity).abs());
                }
                if last > 0. && x <= 0. && t.limits.is_none() {
                    crossings.push(start + dt * last / (last - x));
                }
                let value = t.limits.map_or(x / unit, |[a, z]| (x / unit).clamp(a, z));
                t.keys.push([end, value]);
            }
            let measured = if crossings.len() > 1 {
                Some((crossings[crossings.len() - 1] - crossings[0]) / (crossings.len() - 1) as f64)
            } else {
                None
            };
            reports.push(BodyReport {
                name: b.name.clone(),
                kind: b.kind,
                mass_kg: b.mass_kg,
                center_relative_m: center,
                pivot_inertia_kg_m2: inertia,
                effective_limits: t.limits,
                initial_energy_j: initial,
                final_energy_j: energy(x, v),
                peak_energy_change_j: peak,
                small_angle_period_s: small,
                measured_period_s: measured,
                final_velocity: v / unit,
                impacts,
                rack_deg_per_mm: None,
                reflected_mass_kg: (i == 0 && reflected > 0.).then_some(reflected),
                rack_backlash_deg: None,
                shaft_fit: fit,
            });
        }
        clip.bind(parts)?;
        Ok((clip, reports))
    }
}
