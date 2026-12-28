//! Refine a measured envelope and a small, bounded family of blind cutters.
//! All decisions are made in the registered fitting frames.
use super::*;

#[derive(Debug, Serialize)]
pub struct ContourFit {
    pub samples: usize,
    pub deck_trim_m: f64,
    pub crest_trim_m: f64,
    pub adjusted: usize,
    pub max_change_m: f64,
}

impl Housing {
    pub(super) fn refine_contour(
        &mut self,
        scan: &Scan,
        frame: DMat3,
        angles: Option<&Scan>,
    ) -> ContourFit {
        let mut report = ContourFit {
            samples: 0,
            deck_trim_m: 0.,
            crest_trim_m: 0.,
            adjusted: 0,
            max_change_m: 0.,
        };
        let t = self.tolerance_m;
        let mut bins = vec![vec![Vec::new(); SPOKES]; LAYERS];
        let pitch = (self.deck_m - self.rear_m) / (LAYERS - 1) as f64;
        let angle = std::f64::consts::TAU / SPOKES as f64;
        for pixel in scan
            .pixels
            .iter()
            .chain(angles.into_iter().flat_map(|s| s.pixels.iter()))
        {
            let p = frame.transpose() * (pixel.p - self.recess.entry_m);
            let y = (p.y - self.rear_m) / pitch;
            if !(0. ..=(LAYERS - 1) as f64).contains(&y) {
                continue;
            }
            let a = (-p.z).atan2(p.x).rem_euclid(std::f64::consts::TAU) / angle;
            let i = a.floor() as usize % SPOKES;
            let next = (i + 1) % SPOKES;
            let j = (y.floor() as usize).min(LAYERS - 2);
            let radius = |k: usize| {
                let r = self.sections[j].radii_m[k];
                r + (self.sections[j + 1].radii_m[k] - r) * (y - j as f64)
            };
            let u = ray(i) * radius(i);
            let v = ray(next) * radius(next);
            let n = (v - u).cross(V::Y).normalize();
            let eye = frame.transpose() * (pixel.eye - pixel.p);
            if n.dot(eye) < 0.55 * eye.length() {
                continue;
            }
            // Convert a facet-normal discrepancy to a radial correction.
            let delta = (p - u).dot(n) * radial(p) / p.dot(n);
            if delta.abs() <= 2.5 * t {
                bins[y.round() as usize][a.round() as usize % SPOKES].push(delta);
                report.samples += 1;
            }
        }
        for (row, section) in bins.into_iter().zip(&mut self.sections) {
            for (samples, r) in row.into_iter().zip(&mut section.radii_m) {
                if samples.len() >= 12 {
                    let residual = q(samples, 50);
                    // Positive corrections can conceal measured free space.
                    let gain = if angles.is_some() && residual > 0. {
                        0.55
                    } else {
                        0.85
                    };
                    let delta = (gain * residual).clamp(-1.5 * t, 1.5 * t);
                    *r += delta;
                    report.adjusted += 1;
                    report.max_change_m = report.max_change_m.max(delta.abs());
                }
            }
        }
        // Check whether the two upper rings block repeated sight lines.
        // Lower them only within the original sampling uncertainty.
        let correction = |height: f64, radii: &[f64]| {
            for k in 0..=5 {
                let offset = k as f64 * 0.25 * t;
                let mut blocked = 0;
                for (i, r) in radii.iter().enumerate() {
                    let p = self.recess.entry_m + frame * (ray(i) * *r + V::Y * (height - offset));
                    let (mut seen, mut free) = (0, 0);
                    for f in &scan.frames {
                        if let Some(d) = f.depth_difference(p) {
                            seen += 1;
                            free += usize::from(d > 5. * t);
                        }
                    }
                    if free >= 2 && free * 8 >= seen {
                        blocked += 1
                    }
                }
                if blocked * 3 < SPOKES || k == 5 {
                    // Ignore the first half tolerance at a silhouette.
                    return (offset - 0.5 * t).max(0.);
                }
            }
            0.
        };
        report.deck_trim_m = correction(self.deck_m, &self.sections[LAYERS - 1].radii_m)
            .min((self.deck_m - self.rear_m - 4. * t).max(0.));
        report.crest_trim_m = correction(self.crest_m, &[self.crest_radius_m; SPOKES])
            .min(self.crest_m - t)
            .min(self.crest_m - self.deck_m - t);
        let gap = self.crest_m - self.deck_m;
        self.deck_m -= report.deck_trim_m;
        self.crest_m -= report.crest_trim_m;
        if let Some(ring) = &mut self.transition {
            let f = (ring.height_m - self.deck_m - report.deck_trim_m) / gap;
            ring.height_m = self.deck_m + f * (self.crest_m - self.deck_m);
        }
        for (i, layer) in self.sections.iter_mut().enumerate() {
            layer.height_m =
                self.rear_m + (self.deck_m - self.rear_m) * i as f64 / (LAYERS - 1) as f64;
        }
        report
    }
}

#[derive(Debug, Serialize)]
pub struct CutProfile {
    pub corner_m: f64,
    pub step: Option<WallStep>,
    pub fillet_m: f64,
    pub fillet_returns: usize,
    pub tested_rays: usize,
    pub initial_errors: usize,
    pub fitted_errors: usize,
}

#[derive(Debug, Serialize)]
pub struct WallStep {
    pub depth_m: f64,
    pub inner_width_m: f64,
    pub inner_shift_m: f64,
    pub inner_span_m: f64,
    pub retained_ledge: usize,
    pub ledge_returns: usize,
    pub deep_returns: usize,
    pub paired_views: usize,
}

#[derive(Clone, Copy)]
struct Sample {
    u: f64,
    y: f64,
    d: f64,
    eye: usize,
    du: f64,
    dy: f64,
}
impl Sample {
    fn at(self, depth: f64) -> Self {
        Self {
            u: self.u + self.du * depth,
            y: self.y + self.dy * depth,
            ..self
        }
    }
}

#[derive(Clone, Copy)]
struct Outline {
    u: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
}
impl Outline {
    fn distance(&self, p: &Sample) -> f64 {
        let x = (p.u - self.u).abs() - self.w + self.r;
        let y = (p.y - self.y).abs() - self.h + self.r;
        x.max(0.).hypot(y.max(0.)) + x.max(y).min(0.) - self.r
    }
    fn score(&self, data: &[Sample], level: f64, t: f64) -> (f64, usize) {
        let mut loss = 0.;
        let mut errors = 0;
        for p in data {
            let d = self.distance(p) * if p.d > level { 1. } else { -1. };
            errors += usize::from(d > 0.);
            loss += (0.5 + d / (0.65 * t)).clamp(0., 1.);
        }
        (loss, errors)
    }
    fn optimize(
        mut self,
        data: &[Sample],
        level: f64,
        t: f64,
        round: f64,
        limit: Option<Self>,
    ) -> Self {
        let seed = self;
        let mut cost = self.score(data, level, t).0;
        for step in [0.6, 0.35, 0.2, 0.1, 0.05] {
            for k in 0..4 {
                let base = self;
                for sign in [-1., 1.] {
                    let mut trial = base;
                    let d = step * t * sign;
                    match k {
                        0 if limit.is_none() => trial.u += d,
                        1 if limit.is_none() => trial.y += d,
                        2 => trial.w += d,
                        3 => trial.h += d,
                        _ => continue,
                    }
                    if trial.w.min(trial.h) < 1.1 * t
                        || trial.w > seed.w + t
                        || trial.h > seed.h + t
                        || limit.is_some_and(|o| {
                            trial.w > o.w - 0.35 * t
                                || trial.h + (trial.y - o.y).abs() > o.h - 0.35 * t
                                || trial.h < (trial.y - o.y).abs() + 0.1 * o.h
                        })
                    {
                        continue;
                    }
                    trial.r = round * trial.w.min(trial.h);
                    let loss = trial.score(data, level, t).0;
                    if loss < cost {
                        self = trial;
                        cost = loss
                    }
                }
            }
        }
        self
    }
}

impl Face {
    fn samples(&self, cut: &SideCut, scan: &Scan, views: &[usize], body: &Housing) -> Vec<Sample> {
        let mut data = Vec::new();
        let t = self.t;
        let n = self.frame * self.normal;
        let up = self.frame.y_axis;
        let tangent = n.cross(up);
        for (eye, &id) in views.iter().enumerate() {
            let f = &scan.frames[id];
            let o = f.origin_m - self.center;
            let z = n.dot(o) - self.extent;
            if z <= 0. {
                continue;
            }
            for i in f.indices() {
                let ray = f.direction(i);
                let cos = -n.dot(ray);
                if cos < 0.75 {
                    continue;
                }
                let hit = o + ray * (z / cos);
                let u = hit.dot(tangent);
                let y = hit.dot(up);
                let d = cos * f.depth_mm[i] / 1000. - z;
                if (u - cut.offset_m).abs() > 0.5 * cut.width_m + 2. * t
                    || (y - cut.height_m).abs() > 0.5 * cut.span_m + 2. * t
                    || y < body.rear_m + t
                    || y > body.deck_m - t
                    || d < -2. * t
                    || d >= self.extent - body.recess.radius_m - 0.5 * t
                {
                    continue;
                }
                data.push(Sample {
                    u,
                    y,
                    d,
                    eye,
                    du: ray.dot(tangent) / cos,
                    dy: ray.dot(up) / cos,
                });
            }
        }
        data
    }
    pub(super) fn fit_profile(
        &self,
        cut: &mut SideCut,
        scan: &Scan,
        views: &[usize],
        rows: &[Strip],
        ids: &[usize],
        body: &Housing,
    ) {
        let t = self.t;
        let data = self.samples(cut, scan, views, body);
        let seed = Outline {
            u: cut.offset_m,
            y: cut.height_m,
            w: cut.width_m / 2.,
            h: cut.span_m / 2.,
            r: if cut.kind == "circular" {
                cut.width_m / 2.
            } else {
                0.
            },
        };
        let level = 2.5 * t;
        let initial = seed.score(&data, level, t);
        let sharp = Outline { r: 0., ..seed }.optimize(&data, level, t, 0., None);
        let mut best = sharp;
        let mut cost = sharp.score(&data, level, t).0;
        for fraction in [0.5, 0.75, 1.] {
            let rounded = Outline {
                r: fraction * seed.w.min(seed.h),
                ..seed
            }
            .optimize(&data, level, t, fraction, None);
            let loss = rounded.score(&data, level, t).0;
            // Require support from multiple changed rays for extra curvature.
            let penalty = if seed.r > 0. || best.r > 0. { 0. } else { 3. };
            if loss + penalty < cost {
                cost = loss;
                best = rounded;
            }
        }
        if best.r > 0. && (seed.r > 0. || best.w.min(best.h) > 0.88 * best.w.max(best.h)) {
            let r = (best.w + best.h) / 2.;
            let circle = Outline {
                w: r,
                h: r,
                r,
                ..best
            };
            if circle.score(&data, level, t).0 <= cost + if seed.r > 0. { 8. } else { 3. } {
                best = circle;
            }
        }
        if best.score(&data, level, t).0 > initial.0 {
            best = seed
        }
        let mut circle = best.r == best.w && best.r == best.h;
        let mut depth = cut.depth_m;
        let mut step = fit_step(&data, best, t, circle);
        if step.is_none()
            && best.r > 0.
            && let Some(alt) = fit_step(&data, sharp, t, false)
        {
            best = sharp;
            circle = false;
            step = Some(alt);
        }
        if !circle {
            best.r = best.r.min(0.99 * best.w.min(best.h));
        }
        let (floor, inner) = if let Some((wall, bottom)) = &step {
            depth = *bottom;
            (wall.depth_m, wall.inner_width_m / 2.)
        } else {
            (0., best.w)
        };
        let (fillet_m, fillet_returns) = if circle {
            fillet(&data, best, inner, depth, floor, t)
        } else {
            (0., 0)
        };
        let depths: Vec<_> = ids
            .iter()
            .flat_map(|&id| &rows[id].hits)
            .map(|p| (p.d - depth).abs())
            .filter(|d| *d <= 1.5 * t)
            .collect();
        if depths.len() < 8 {
            return;
        }
        cut.backing_points = depths.len();
        cut.backing_mad_m = q(depths, 50);
        cut.depth_m = depth;
        cut.offset_m = best.u;
        cut.height_m = best.y;
        cut.width_m = 2. * best.w;
        cut.span_m = 2. * best.h;
        cut.entry_m = self.center
            + self.frame
                * (self.normal * self.extent + self.normal.cross(V::Y) * best.u + V::Y * best.y);
        cut.kind = if circle {
            "circular"
        } else if best.r > 0. {
            "rounded_slot"
        } else if best.w.min(best.h) < 0.6 * best.w.max(best.h) {
            "slot"
        } else {
            "rectangular"
        };
        cut.profile = Some(CutProfile {
            corner_m: best.r,
            step: step.map(|x| x.0),
            fillet_m,
            fillet_returns,
            tested_rays: data.len(),
            initial_errors: initial.1,
            fitted_errors: best.score(&data, level, t).1,
        });
    }
}

// Split by depth, then require a spatially nested footprint. Two modes
// alone could be a noisy wall or two cameras with different calibration.
fn fit_step(data: &[Sample], outer: Outline, t: f64, circle: bool) -> Option<(WallStep, f64)> {
    let interior: Vec<_> = data
        .iter()
        .filter(|p| outer.distance(p) < 0. && p.d > 2.5 * t)
        .collect();
    let count = interior.len();
    if count < 60 {
        return None;
    }
    let values = || interior.iter().map(|p| p.d).collect();
    let mut a = q(values(), 20);
    let mut b = q(values(), 85);
    for _ in 0..5 {
        if b - a < 3. * t {
            return None;
        }
        let (near, far): (Vec<_>, Vec<_>) = interior
            .iter()
            .map(|p| p.d)
            .partition(|&d| d < 0.5 * (a + b));
        if near.len().min(far.len()) < 18 || near.len().min(far.len()) * 9 < count {
            return None;
        }
        a = q(near, 50);
        b = q(far, 50);
    }
    if b - a < 3. * t {
        return None;
    }
    let level = (a + b) / 2.;
    let mut seen = BTreeMap::new();
    let mut rays = Vec::new();
    let mut deep = 0;
    for p in interior {
        if (p.d - a).abs().min((p.d - b).abs()) > 1.5 * t {
            continue;
        }
        let is_deep = usize::from(p.d > level);
        seen.entry(p.eye).or_insert([0; 2])[is_deep] += 1;
        deep += is_deep;
        rays.push(p.at(a));
    }
    let paired_views = seen.values().filter(|v| v[0] >= 5 && v[1] >= 5).count();
    if paired_views < 2 || rays.len() * 4 < 3 * count {
        return None;
    }
    let extent = |f: fn(&Sample) -> f64, center: f64| {
        q(
            rays.iter()
                .filter(|p| p.d > level)
                .map(|p| (f(p) - center).abs())
                .collect(),
            95,
        ) + 0.2 * t
    };
    let w = extent(|p| p.u, outer.u).min(outer.w - 0.35 * t);
    let h = extent(|p| p.y, outer.y).min(outer.h - 0.35 * t);
    let mut inner = Outline {
        w,
        h,
        r: 0.,
        ..outer
    };
    if circle {
        let r = (w + h) * 0.5;
        inner = Outline {
            w: r,
            h: r,
            r,
            ..inner
        };
        for i in 1..=16 {
            let r = outer.r - (0.35 + 0.25 * i as f64) * t;
            if r < 1.2 * t {
                break;
            }
            let alt = Outline {
                w: r,
                h: r,
                r,
                ..inner
            };
            if alt.score(&rays, level, t).0 < inner.score(&rays, level, t).0 {
                inner = alt
            }
        }
    } else {
        // A deep horizontal band can occupy nearly all of a broad
        // opening. Search a range of spans before refining its width.
        let mut cost = inner.score(&rays, level, t).0;
        for j in 1..=16 {
            let h = (outer.h - 0.35 * t) * j as f64 / 16.;
            if h < 1.2 * t {
                continue;
            }
            for k in -4..=4 {
                let shift = (outer.h - h - 0.35 * t) * k as f64 / 4.;
                if shift.abs() > h - 0.1 * outer.h {
                    continue;
                }
                let alt = Outline {
                    h,
                    y: outer.y + shift,
                    ..inner
                };
                let trial = alt.score(&rays, level, t).0;
                if trial < cost {
                    inner = alt;
                    cost = trial
                }
            }
        }
        inner = inner.optimize(&rays, level, t, 0., Some(outer));
        // The inner box must also clear the rounded corners.
        if outer.distance(&Sample {
            u: outer.u + inner.w,
            y: outer.y + (inner.y - outer.y).abs() + inner.h,
            ..rays[0]
        }) > -0.1 * t
        {
            return None;
        }
    }
    let errors = inner.score(&rays, level, t).1;
    let shallow = rays.len() - deep;
    if inner.w.min(inner.h) < 1.2 * t
        || errors * 10 >= 7 * deep.min(shallow)
        || errors * 100 > 27 * rays.len()
    {
        return None;
    }
    Some((
        WallStep {
            depth_m: a,
            inner_width_m: 2. * inner.w,
            inner_span_m: 2. * inner.h,
            inner_shift_m: inner.y - outer.y,
            retained_ledge: 0,
            ledge_returns: shallow,
            deep_returns: deep,
            paired_views,
        },
        if circle {
            q(
                rays.iter().filter(|p| p.d > level).map(|p| p.d).collect(),
                85,
            )
        } else {
            b
        },
    ))
}

// Fit a quarter circle to the return coordinates in an axial section.
// Compare orthogonal distances to both the flat base and the straight
// wall. A fillet must improve the combined section in multiple views.
fn fillet(data: &[Sample], outer: Outline, r: f64, depth: f64, floor: f64, t: f64) -> (f64, usize) {
    let mut section = Vec::new();
    for p in data {
        if p.d <= floor + t {
            continue;
        }
        let h = p.at(p.d);
        let x = r - (h.u - outer.u).hypot(h.y - outer.y);
        let y = depth - p.d;
        if x >= -0.5 * t && y >= -0.5 * t {
            section.push((x, y, p.eye))
        }
    }
    let loss = |f: f64| {
        let mut support = BTreeMap::new();
        let mut error = 0.;
        for &(x, y, eye) in &section {
            let sharp = x.abs().min(y.abs());
            let dist = if x < f && y < f {
                ((f - x).hypot(f - y) - f).abs()
            } else {
                sharp
            };
            if sharp - dist > 0.12 * t {
                *support.entry(eye).or_insert(0usize) += 1
            }
            error += dist.min(t);
        }
        (error, support)
    };
    let mut best = loss(0.).0 * 0.8;
    let mut result = (0., 0);
    for i in 4..=24 {
        let f = t * i as f64 / 5.;
        if f > 0.77 * r || f > depth - floor - t {
            break;
        }
        let (score, hits) = loss(f);
        if score < best && hits.values().filter(|&&n| n >= 4).count() >= 2 {
            best = score;
            result = (f, hits.values().sum());
        }
    }
    result
}

impl SideCut {
    pub(super) fn profile_tools(
        &self,
        profile: &CutProfile,
        s: &mut String,
        i: usize,
        margin: f64,
        theta: f64,
    ) {
        let face = metres(self.face_m);
        let extra = metres(margin);
        let place = format!(
            " | translate({face} * spread,level{i},offset{i}) | rotate(0deg,{theta}deg,0deg)"
        );
        let reach = format!("reach{i}");
        let ledge = format!("ledge{i}");
        let length = if let Some(step) = &profile.step {
            writeln!(s, "param {ledge} = {}", metres(step.depth_m)).unwrap();
            &ledge
        } else {
            &reach
        };
        if self.kind == "circular" {
            writeln!(s, "param port{i} = {}", metres(self.width_m / 2.)).unwrap();
            let bottom = if let Some(step) = &profile.step {
                writeln!(s, "param pilot{i} = {}", metres(step.inner_width_m / 2.)).unwrap();
                format!("pilot{i}")
            } else {
                format!("port{i}")
            };
            if profile.fillet_m > 0. {
                writeln!(s, "param fillet{i} = {}", metres(profile.fillet_m)).unwrap();
            }
            write!(s, "side{i} = revolve(64,0,-{reach}").unwrap();
            if profile.fillet_m > 0. {
                for k in 0..=8 {
                    let (a, b) = (std::f64::consts::FRAC_PI_2 * k as f64 / 8.).sin_cos();
                    write!(
                        s,
                        ",{bottom} - fillet{i} * {:.12},-{reach} + fillet{i} * {:.12}",
                        1. - a,
                        1. - b
                    )
                    .unwrap();
                }
            } else {
                write!(s, ",{bottom},-{reach}").unwrap()
            }
            if profile.step.is_some() {
                write!(s, ",{bottom},-{ledge},port{i},-{ledge}").unwrap()
            }
            writeln!(
                s,
                ",port{i},{extra},0,{extra}) | rotate(0deg,0deg,-90deg){place}"
            )
            .unwrap();
            return;
        }
        writeln!(
            s,
            "param span{i} = {}\nparam slot{i} = {}",
            metres(self.span_m),
            metres(self.width_m)
        )
        .unwrap();
        if profile.corner_m > 0. {
            // The loft winding is in (x,-z). Rotate its Y axis to X.
            let r = profile.corner_m;
            writeln!(s, "param corner{i} = {}", metres(r)).unwrap();
            let mut ring = String::new();
            for (j, (x, y)) in [(1, 1), (-1, 1), (-1, -1), (1, -1)].into_iter().enumerate() {
                for k in 0..=8 {
                    let (a, b) =
                        (std::f64::consts::FRAC_PI_2 * (j as f64 + k as f64 / 8.)).sin_cos();
                    write!(ring,",span{i} * {x} / 2 + corner{i} * {:.12},slot{i} * {y} / 2 + corner{i} * {:.12}",b-x as f64,a-y as f64).unwrap();
                }
            }
            writeln!(
                s,
                "side{i} = loft(36,-{length}{ring},{extra}{ring}) | rotate(0deg,0deg,-90deg){place}"
            )
            .unwrap();
        } else {
            writeln!(s,"side{i} = box({length} + {extra},span{i},slot{i}) | translate(({extra} - {length}) / 2,0,0){place}").unwrap();
        }
        if let Some(step) = &profile.step {
            writeln!(
                s,
                "param inset{i} = {}\nparam rise{i} = {}",
                metres(step.inner_width_m),
                metres(step.inner_span_m)
            )
            .unwrap();
            writeln!(s, "param shift{i} = {}", metres(step.inner_shift_m)).unwrap();
            if let Some(w) = self.oblique.as_ref().and_then(|o| o.wall.as_ref()) {
                w.write_inner(s, i, &place);
                return;
            }
            writeln!(s,"inner{i} = box({reach} + {extra},rise{i},inset{i}) | translate(({extra} - {reach}) / 2,shift{i},0){place}").unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BODY: &str = include_str!("../../../../../artifacts/m10/details/fine-body.json");
    const SIDES: &str = include_str!("../../../../../artifacts/m10/details/fine-side.json");

    #[test]
    fn distinguish_rounded_slots_stepped_walls_and_small_ports() {
        let result = Scan::parse_recesses(BODY)
            .unwrap()
            .infer_housing()
            .unwrap()
            .with_detailed_side_views(&Scan::parse_recesses(SIDES).unwrap())
            .unwrap();
        let sides = result.sides.unwrap();
        let c = &sides.cuts;
        assert_eq!(
            c.iter().map(|c| c.kind).collect::<Vec<_>>(),
            [
                "rounded_slot",
                "circular",
                "circular",
                "rectangular",
                "rounded_slot"
            ]
        );
        let p = |i: usize| c[i].profile.as_ref().unwrap();
        for i in [0, 4] {
            assert!((p(i).corner_m - 0.006).abs() < 0.001);
            assert!(p(i).fitted_errors < p(i).initial_errors);
            assert!(p(i).step.is_none());
        }
        assert!((c[1].width_m - 0.007).abs() < 0.001);
        assert!(p(1).step.is_none());
        for i in [2, 3] {
            let ledge = p(i).step.as_ref().unwrap();
            assert!(ledge.paired_views >= 2 && ledge.retained_ledge >= 8);
            assert!((ledge.depth_m - 0.008).abs() < 0.002);
            assert!((ledge.inner_width_m - 0.016).abs() < 0.002);
            assert!(c[i].depth_m > ledge.depth_m + 0.006);
        }
        assert!((p(2).fillet_m - 0.005).abs() < 0.001);
        assert!(p(2).fillet_returns >= 8);
        assert_eq!(p(3).fillet_m, 0.);
        let contour = sides.contour.unwrap();
        assert!(contour.adjusted > 0 && contour.max_change_m <= 0.003);
        assert_eq!(contour.deck_trim_m, 0.);
    }

    #[test]
    fn separate_camera_bias_from_nested_geometry() {
        let rect = Outline {
            u: 0.,
            y: 0.,
            w: 0.012,
            h: 0.012,
            r: 0.,
        };
        let mut samples = Vec::new();
        for i in -10i32..=10 {
            for j in -10i32..=10 {
                let inner = i.abs() < 7 && j.abs() < 7;
                samples.push(Sample {
                    u: i as f64 / 1000.,
                    y: j as f64 / 1000.,
                    eye: usize::from(inner),
                    d: if inner { 0.018 } else { 0.008 },
                    du: 0.,
                    dy: 0.,
                });
            }
        }
        assert!(fit_step(&samples, rect, 0.002, false).is_none());
        for (i, p) in samples.iter_mut().enumerate() {
            p.eye = i % 2
        }
        assert!(fit_step(&samples, rect, 0.002, false).is_some());
        for p in &mut samples {
            p.d = if p.u < 0. { 0.018 } else { 0.008 };
        }
        assert!(fit_step(&samples, rect, 0.002, false).is_none());
    }
    #[test]
    fn sharp_slots_stay_sharp_without_a_second_floor() {
        let result = Scan::parse_recesses(include_str!(
            "../../../../../artifacts/m10/lateral/multi-body.json"
        ))
        .unwrap()
        .infer_housing()
        .unwrap()
        .with_detailed_side_views(
            &Scan::parse_recesses(include_str!(
                "../../../../../artifacts/m10/lateral/multi-sides.json"
            ))
            .unwrap(),
        )
        .unwrap();
        let cuts = result.sides.unwrap().cuts;
        assert_eq!(cuts.len(), 5);
        for (i, c) in cuts.iter().enumerate() {
            let p = c.profile.as_ref().unwrap();
            assert!(p.step.is_none() && p.fillet_m == 0.);
            if (1..=3).contains(&i) {
                assert_eq!(p.corner_m, 0.)
            }
        }
    }
}
