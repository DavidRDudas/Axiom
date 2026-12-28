//! Recover a star-shaped housing with one dominant flat-bottomed opening.
//! The native program contains measured radial sections and an editable step.
use super::*;
use std::collections::BTreeMap;
mod lateral;
pub use lateral::{ContourFit, CutProfile, InnerWall, ObliqueFit, SideCut, SideFit, WallStep};

const SPOKES: usize = 48;
const LAYERS: usize = 7;
#[derive(Debug, Serialize)]
pub struct Section {
    pub height_m: f64,
    pub radii_m: Vec<f64>,
}
#[derive(Serialize)]
pub struct Housing {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sides: Option<SideFit>,
    pub recess: Recess,
    pub rear_m: f64,
    pub deck_m: f64,
    pub crest_m: f64,
    pub crest_radius_m: f64,
    pub transition: Option<Section>,
    pub shoulder_radius_m: f64,
    pub sections: Vec<Section>,
    pub rotation_deg: V,
    pub projection_tests: usize,
    pub counts: BTreeMap<char, usize>,
    pub views: Vec<LabelMap>,
    pub tolerance_m: f64,
    pub link_m: f64,
    #[serde(skip)]
    pub source: String,
    #[serde(skip)]
    pub samples: Vec<V>,
}
fn radial(p: V) -> f64 {
    p.x.hypot(p.z)
}
fn q(mut v: Vec<f64>, pct: usize) -> f64 {
    v.sort_unstable_by(f64::total_cmp);
    v[(v.len() - 1) * pct / 100]
}
fn ray(i: usize) -> V {
    let (s, c) = (std::f64::consts::TAU * i as f64 / SPOKES as f64).sin_cos();
    V::new(c, 0., -s)
}
fn seen(label: char) -> bool {
    !matches!(label, '?' | '-')
}
impl Scan {
    fn housing_recess(&self, s: &Segmentation, extent: f64, sign: f64) -> Result<Recess> {
        let axis = s.axis * sign;
        let eyes = self
            .cameras
            .iter()
            .copied()
            .filter(|(_, f)| -axis.dot(*f) > 0.92)
            .collect();
        let local = orientation::cylinder_frame(axis).transpose();
        let crop = self.crop(eyes, |p| radial(local * (p - s.focus_m)) <= extent * 0.82);
        crop.infer_recess()
    }
    pub fn infer_housing(&self) -> Result<Housing> {
        let seg = self.segment()?;
        let t = self.cloud().tolerance_m;
        let link = self.cloud().link_m;
        if seg.foreground < 600 || seg.orientation_separation < 0.15 {
            return Err("need a resolved orbit axis and at least 600 foreground returns".into());
        }
        let rough = orientation::cylinder_frame(seg.axis).transpose();
        let foreground = self
            .pixels
            .iter()
            .zip(&seg.labels)
            .filter_map(|(p, &l)| seen(l).then_some(p));
        let extent = q(
            foreground
                .clone()
                .map(|p| radial(rough * (p.p - seg.focus_m)))
                .collect(),
            90,
        );
        let recess = match (
            self.housing_recess(&seg, extent, 1.),
            self.housing_recess(&seg, extent, -1.),
        ) {
            (Ok(r), Err(_)) | (Err(_), Ok(r)) => r,
            (Ok(_), Ok(_)) => return Err("ambiguous opposed openings".into()),
            (Err(a), Err(b)) => {
                return Err(format!(
                    "no unique supported opening on either face: {a} / {b}"
                ));
            }
        };
        let frame = orientation::cylinder_frame(recess.outward);
        let local = |p: V| frame.transpose() * (p - recess.entry_m);
        let r = recess.radius_m;
        let mut front = Vec::new();
        let mut rear = Vec::new();
        let mut eyes = [Vec::new(), Vec::new()];
        for pixel in foreground.clone() {
            let p = local(pixel.p);
            let eye = local(pixel.eye);
            let distance = radial(p);
            if distance > extent * 1.3 {
                continue;
            }
            let slope = eye.y / eye.length();
            if slope < -0.9 && distance < extent * 0.8 {
                rear.push(p.y);
                if !eyes[0].contains(&pixel.eye) {
                    eyes[0].push(pixel.eye)
                }
            }
            if slope > 0.9 && distance > r + t && p.y > -3. * t {
                front.push((distance, p.y));
                if !eyes[1].contains(&pixel.eye) {
                    eyes[1].push(pixel.eye)
                }
            }
        }
        if eyes.iter().any(|v| v.len() < 3) || front.len() < 128 || rear.len() < 128 {
            return Err("housing needs at least three near-axial views on each side".into());
        }
        let rear_m = q(rear.clone(), 50);
        if rear_m > -recess.depth_m - 3. * t
            || rear
                .iter()
                .filter(|h| (**h - rear_m).abs() <= 2. * t)
                .count()
                * 4
                < rear.len() * 3
        {
            return Err("inconsistent rear face or insufficient stock below pocket".into());
        }
        let deck: Vec<_> = front
            .iter()
            .filter_map(|&(d, h)| (d > r + 6. * t && d < extent).then_some(h))
            .collect();
        if deck.len() < 48 {
            return Err("insufficient deck around the opening".into());
        }
        let deck_m = q(deck, 50);
        if deck_m - rear_m <= 4. * t {
            return Err("insufficient height for radial sections".into());
        }
        let crest: Vec<_> = front
            .iter()
            .copied()
            .filter(|&(d, h)| d < r + 6. * t && h > deck_m + 1.5 * t)
            .collect();
        if crest.len() < 32 {
            return Err("raised rim lacks radial evidence".into());
        }
        let crest_m = q(crest.iter().map(|p| p.1).collect(), 50);
        let crest_radius_m = q(crest.iter().map(|p| p.0).collect(), 80);
        let shoulder_radius_m = q(crest.iter().map(|p| p.0).collect(), 15);
        if shoulder_radius_m <= r + t || crest_radius_m <= shoulder_radius_m + t || crest_m <= t {
            return Err("unresolved raised rim".into());
        }
        let mut sections = Vec::new();
        let mut projection_tests = seg.projection_tests;
        let step = t * 0.5;
        let limit = extent * 1.6;
        let steps = (limit / step).ceil() as usize;
        if !(16..=256).contains(&steps) {
            return Err("housing radius exceeds 256 radial probes".into());
        }
        for j in 0..LAYERS {
            let h = rear_m + (deck_m - rear_m) * (j as f64 / (LAYERS - 1) as f64);
            let sample = h.clamp(rear_m + 2. * t, deck_m - 2. * t);
            let mut raw = Vec::new();
            for i in 0..SPOKES {
                let dir = ray(i);
                let mut hits = 0;
                let mut boundary = None;
                for k in (1..=steps).rev() {
                    let radius = k as f64 * step;
                    let p = recess.entry_m + frame * (V::Y * sample + dir * radius);
                    let v = self.votes(p, t, seg.axis);
                    projection_tests += self.frames.len();
                    if v.seen * 2 >= self.cameras.len()
                        && v.free * 6 <= v.seen
                        && v.axial.iter().all(|a| *a >= 2)
                    {
                        hits += 1;
                        if hits == 3 {
                            boundary = Some(radius + 2.5 * step);
                            break;
                        }
                    } else {
                        hits = 0
                    }
                }
                let d = boundary.ok_or("missing radial section evidence")?;
                if d <= r + t || d >= limit - step {
                    return Err("unresolved radial boundary".into());
                }
                raw.push(d);
            }
            let radii_m = (0..SPOKES)
                .map(|i| {
                    0.6 * raw[i] + 0.2 * (raw[(i + 1) % SPOKES] + raw[(i + SPOKES - 1) % SPOKES])
                })
                .collect();
            sections.push(Section {
                height_m: h,
                radii_m,
            });
        }
        // A narrow fillet or chamfer can end well before the edge. Look
        // for the first observed band returning to the deck level.
        let mut transition = None;
        for k in 2..=8 {
            let d = crest_radius_m + step * k as f64;
            let band: Vec<_> = front
                .iter()
                .filter_map(|&(r, y)| ((r - d).abs() <= step).then_some(y))
                .collect();
            if band.len() < 24 {
                continue;
            }
            let level = q(band, 50);
            if (level - deck_m).abs() <= t {
                let height_m = level.clamp(deck_m + 0.05 * t, deck_m + 0.5 * (crest_m - deck_m));
                let radii_m = sections[LAYERS - 1]
                    .radii_m
                    .iter()
                    .map(|outer| {
                        if *outer > d {
                            d
                        } else {
                            outer
                                + (crest_radius_m - outer) * (height_m - deck_m)
                                    / (crest_m - deck_m)
                        }
                    })
                    .collect();
                transition = Some(Section { height_m, radii_m });
                break;
            }
        }
        let mut counts = BTreeMap::new();
        let mut samples = Vec::new();
        let mut labels = seg.labels;
        for (label, pixel) in labels.iter_mut().zip(&self.pixels) {
            if seen(*label) {
                let p = local(pixel.p);
                let d = radial(p);
                *label = if p.y < rear_m - 3. * t || p.y > crest_m + 3. * t || d > extent * 1.35 {
                    '?'
                } else if p.y <= rear_m + 2. * t {
                    'B'
                } else if d < r && (p.y + recess.depth_m).abs() < 2. * t {
                    'F'
                } else if (d - r).abs() <= 2. * t && p.y < -t {
                    'W'
                } else if d <= shoulder_radius_m + t && p.y.abs() <= 2. * t {
                    'T'
                } else if d <= crest_radius_m + 2. * t && p.y > deck_m + t {
                    'L'
                } else if p.y >= deck_m - 2. * t {
                    'D'
                } else {
                    'S'
                };
                if seen(*label) {
                    samples.push(pixel.p)
                }
            }
            *counts.entry(*label).or_insert(0) += 1;
        }
        if samples.len() < 600
            || ['B', 'D', 'F', 'L', 'S', 'T', 'W']
                .iter()
                .any(|label| counts.get(label).copied().unwrap_or(0) < 24)
        {
            return Err("insufficient samples on one or more housing surfaces".into());
        }
        samples.sort_by(order);
        let views = self.label_maps(&labels);
        let mut h = Housing {
            sides: None,
            recess,
            rear_m,
            deck_m,
            crest_m,
            crest_radius_m,
            transition,
            shoulder_radius_m,
            sections,
            rotation_deg: orientation::angles(frame),
            projection_tests,
            counts,
            views,
            tolerance_m: t,
            link_m: link,
            samples,
            source: String::new(),
        };
        h.source = h.program();
        Ok(h)
    }
}

impl Housing {
    fn program(&self) -> String {
        let mut s = String::from(
            "# Experimental measured housing. Smoothed radial profiles, circular pocket and rim.\n",
        );
        for (name, value) in [
            ("radius", self.recess.radius_m),
            ("depth", self.recess.depth_m),
            ("back", -self.rear_m),
            ("deck", self.deck_m),
            ("crest", self.crest_m),
            ("outer", self.crest_radius_m),
            ("shoulder", self.shoulder_radius_m),
        ] {
            writeln!(s, "param {name} = {}", metres(value)).unwrap();
        }
        writeln!(s, "param spread = 1\nstock = loft({SPOKES},").unwrap();
        for (j, layer) in self.sections.iter().enumerate() {
            write!(
                s,
                " -back + (deck + back) * {}",
                j as f64 / (LAYERS - 1) as f64
            )
            .unwrap();
            for (i, r) in layer.radii_m.iter().enumerate() {
                let p = ray(i) * *r;
                write!(s, ",{} * spread,{} * spread", metres(p.x), metres(-p.z)).unwrap();
            }
            s.push_str(",\n");
        }
        if let Some(ring) = &self.transition {
            write!(
                s,
                " deck + (crest - deck) * {}",
                (ring.height_m - self.deck_m) / (self.crest_m - self.deck_m)
            )
            .unwrap();
            for (i, r) in ring.radii_m.iter().enumerate() {
                let p = ray(i) * *r;
                write!(s, ",{},{}", metres(p.x), metres(-p.z)).unwrap();
            }
            s.push_str(",\n");
        }
        s.push_str(" crest");
        for i in 0..SPOKES {
            let p = ray(i);
            write!(s, ",outer * {:.12},outer * {:.12}", p.x, -p.z).unwrap();
        }
        s.push_str(")\nstep = revolve(96, 0,-depth, radius,-depth, radius,0, shoulder,0, shoulder,crest + 1mm, 0,crest + 1mm)\n");
        let mut body = "difference(stock,step)".to_owned();
        if let Some(sides) = &self.sides {
            for (i, cut) in sides.cuts.iter().enumerate() {
                cut.write_tool(&mut s, i, self.link_m);
                body = format!("difference({body},side{i})");
                if cut.kind != "circular" && cut.profile.as_ref().is_some_and(|p| p.step.is_some())
                {
                    body = format!("difference({body},inner{i})");
                }
            }
        }
        let a = self.rotation_deg;
        let p = self.recess.entry_m;
        writeln!(
            s,
            "housing = {body} | rotate({}deg,{}deg,{}deg) | translate({},{},{})",
            a.x,
            a.y,
            a.z,
            metres(p.x),
            metres(p.y),
            metres(p.z)
        )
        .unwrap();
        s
    }
}
