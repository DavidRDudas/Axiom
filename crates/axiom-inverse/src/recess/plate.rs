//! A deliberately restricted stock-and-bores model. All six outer planes,
//! both lips of a through passage and every blind floor need observations.
use super::*;
mod faces;
mod holes;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Bore {
    Blind,
    Through,
}

#[derive(Debug, Serialize)]
pub struct Opening {
    pub kind: Bore,
    pub entry_side: i8,
    pub offset_xz_m: [f64; 2],
    pub radius_m: f64,
    pub depth_m: f64,
    pub entry_edges: usize,
    pub exit_edges: usize,
    pub wall_points: usize,
    pub floor_points: usize,
    pub background_rays: [usize; 2],
}
impl Opening {
    fn center(&self) -> V {
        V::new(self.offset_xz_m[0], 0., self.offset_xz_m[1])
    }
}
#[derive(Debug, Serialize)]
pub struct Plate {
    pub dimensions_m: V,
    pub origin_m: V,
    pub rotation_deg: V,
    pub face_support: [[usize; 2]; 3],
    pub normal_adjustment_deg: f64,
    pub openings: Vec<Opening>,
    pub object_points: usize,
    pub background_points: usize,
    pub link_m: f64,
    pub tolerance_m: f64,
    #[serde(skip)]
    pub samples: Vec<V>,
    #[serde(skip)]
    pub source: String,
}
struct Ray {
    eye: V,
    p: V,
    neighbors: [Option<V>; 4],
}

// Clip the open sight segment to stock eroded by the measurement tolerance.
// For disjoint convex tools it must lie wholly within one expanded cut.
fn unobstructed(ray: &Ray, half: V, t: f64, cuts: &[Opening]) -> bool {
    let d = ray.p - ray.eye;
    let (mut a, mut b) = (0f64, 1f64);
    for i in 0..3 {
        let extent = half[i] - t;
        if d[i].abs() < 1e-14 {
            if ray.eye[i].abs() >= extent {
                return true;
            }
            continue;
        }
        let u = (-extent - ray.eye[i]) / d[i];
        let v = (extent - ray.eye[i]) / d[i];
        a = a.max(u.min(v));
        b = b.min(u.max(v));
        if a >= b {
            return true;
        }
    }
    cuts.iter().any(|c| {
        [a, b].iter().all(|&s| {
            let p = ray.eye + d * s;
            radial(p - c.center()) <= c.radius_m + t
                && half.y - p.y * f64::from(c.entry_side) <= c.depth_m + t
        })
    })
}
impl Scan {
    pub fn infer_plate(&self) -> Result<Plate> {
        let cloud = self.cloud();
        cloud.validate_samples(65536)?;
        let (t, link) = (cloud.tolerance_m, cloud.link_m);
        let stock = faces::stock(self, t)?;
        let local = |p| stock.frame.transpose() * (p - stock.center);
        let mut rays: Vec<Ray> = self
            .pixels
            .iter()
            .map(|v| Ray {
                eye: local(v.eye),
                p: local(v.p),
                neighbors: v.neighbors.map(|p| p.map(local)),
            })
            .collect();
        rays.sort_by(|a, b| order(&a.eye, &b.eye).then(order(&a.p, &b.p)));
        let openings = holes::openings(&rays, stock.half, t, link)?;
        let mut samples = Vec::new();
        for ray in &rays {
            if !unobstructed(ray, stock.half, t, &openings) {
                return Err("observed ray crosses inferred solid material".into());
            }
            if (ray.p.abs() - stock.half).max_element() <= t {
                samples.push(stock.frame * ray.p + stock.center)
            }
        }
        let mut plate = Plate {
            dimensions_m: stock.half * 2.,
            origin_m: stock.center,
            rotation_deg: orientation::angles(stock.frame),
            normal_adjustment_deg: stock.tilt_deg,
            face_support: stock.support,
            openings,
            object_points: samples.len(),
            background_points: rays.len() - samples.len(),
            link_m: link,
            tolerance_m: t,
            samples,
            source: String::new(),
        };
        plate.source = plate.program();
        Ok(plate)
    }
}
impl Plate {
    fn program(&self) -> String {
        let mut s = String::from(
            "# Rectangular stock with measured openings. Local Y is the thickness axis.\n",
        );
        for (name, v) in ["width", "thickness", "length"]
            .into_iter()
            .zip(self.dimensions_m.to_array())
        {
            writeln!(s, "param {name} = {}", metres(v)).unwrap();
        }
        s.push_str("stock = box(width,thickness,length)\n");
        let mut body = String::from("stock");
        for (i, c) in self.openings.iter().enumerate() {
            for (name, x) in [
                ("radius", c.radius_m),
                ("x", c.offset_xz_m[0]),
                ("z", c.offset_xz_m[1]),
            ] {
                writeln!(s, "param {name}{i} = {}", metres(x)).unwrap();
            }
            let (height, offset) = match c.kind {
                Bore::Through => ("thickness * 1.2".to_owned(), "0".to_owned()),
                Bore::Blind => {
                    writeln!(s, "param depth{i} = {}", metres(c.depth_m)).unwrap();
                    let sign = if c.entry_side > 0 { "" } else { "-" };
                    (
                        format!("depth{i} + thickness * 0.1"),
                        format!("{sign}(thickness * 0.55 - depth{i} / 2)"),
                    )
                }
            };
            writeln!(
                s,
                "cut{i} = cylinder(radius{i},{height},96) | translate(x{i},{offset},z{i})"
            )
            .unwrap();
            body = format!("difference({body},cut{i})");
        }
        let a = self.rotation_deg;
        let p = self.origin_m;
        writeln!(
            s,
            "plate = {body} | rotate({}deg,{}deg,{}deg) | translate({},{},{})",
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_depth_does_not_witness_a_through_path() {
        let mut input: serde_json::Value =
            serde_json::from_str(include_str!("../../../../artifacts/m10/solids/mixed.json"))
                .unwrap();
        for v in input["views"].as_array_mut().unwrap() {
            for d in v["depth_mm"].as_array_mut().unwrap() {
                if d.as_f64().unwrap() > 430. {
                    *d = 0.into()
                }
            }
        }
        let scan = Scan::parse_recesses(&input.to_string()).unwrap();
        let reason = scan.infer_plate().unwrap_err();
        assert!(reason.contains("background"), "{reason}");
    }
    #[test]
    fn crossing_a_blind_floor_is_a_contradiction() {
        let ray = Ray {
            eye: V::Y * 2.,
            p: -V::Y * 2.,
            neighbors: [None; 4],
        };
        let mut hole = Opening {
            entry_side: 1,
            kind: Bore::Blind,
            offset_xz_m: [0.; 2],
            radius_m: 0.5,
            depth_m: 1.7,
            entry_edges: 0,
            exit_edges: 0,
            wall_points: 0,
            floor_points: 0,
            background_rays: [0; 2],
        };
        assert!(!unobstructed(
            &ray,
            V::ONE,
            0.01,
            std::slice::from_ref(&hole)
        ));
        hole.kind = Bore::Through;
        hole.depth_m = 2.;
        assert!(unobstructed(&ray, V::ONE, 0.01, &[hole]));
    }
}
