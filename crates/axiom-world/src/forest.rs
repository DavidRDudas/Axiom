//! High-count woodland with shared translation prototypes and a spatial hash.
use super::Stream;
use serde::Serialize;
use serde_json::{Value, json};
use std::fmt::Write;
const NX: usize = 48;
const NZ: usize = 40;
const PITCH: f64 = 5.5;
const R: f64 = 3.;
const BINS: usize = (NX as f64 * PITCH / R) as usize + 2;
const KINDS: usize = 9;
const HEIGHT: [f64; KINDS] = [4.2, 5.3, 6.75, 7.5, 5.7, 6.5, 4.5, 5.4, 4.8];
const FINISH: [usize; KINDS] = [10, 11, 12, 10, 12, 11, 13, 14, 15];
const PALETTE: &str = "finish(1,0.136,0.165,0.167,0.78,0)
finish(2,0.237,0.379,0.137,0.87,0)
finish(3,0.305,0.413,0.152,0.85,0)
finish(4,0.496,0.52,0.41,0.88,0)
finish(5,0.649,0.494,0.295,0.88,0)
finish(6,0.87,0.916,0.963,0.81,0)
finish(7,0.01,0.29,0.392,0.18,0.19)
finish(10,0.016,0.121,0.088,0.8,0)
finish(11,0.062,0.254,0.155,0.76,0)
finish(12,0.038,0.178,0.093,0.77,0)
finish(13,0.97,0.494,0.035,0.77,0)
finish(14,0.866,0.158,0.029,0.73,0)
finish(15,0.882,0.314,0.013,0.77,0)";
struct Ground {
    h: Vec<f64>,
    phase: f64,
}
impl Ground {
    fn new(root: &Stream) -> Self {
        let phase = root.child(41, 0).uniform(0., std::f64::consts::TAU);
        let mut g = Self { h: vec![], phase };
        for j in 0..=NZ {
            for i in 0..=NX {
                let x = i as f64 * PITCH;
                let z = j as f64 * PITCH;
                // Extend the bed to both row midpoints so neighboring rows share submerged edges.
                let t = (x - g.channel(z)).abs();
                let bed = [z, z - PITCH * 0.5, z + PITCH * 0.5]
                    .map(|s| (x - g.channel(s)).abs())
                    .into_iter()
                    .fold(f64::INFINITY, f64::min);
                let bank = ((bed - 5.6) / 6.).clamp(0., 1.);
                let ramp = (t / 55.).min(1.);
                let bowl = (1. - z / 212.).max(0.).powi(3);
                let ripple =
                    (x * 0.13 - z * 0.069).sin() + 0.71 * (z * 0.22 + x * 0.058 + phase).cos();
                let range =
                    22. + 8. * (x * 0.146 + phase).cos() + 8. * (x * 0.078 + 0.17 * z).cos();
                let noise = root.child(42, j * (NX + 1) + i).uniform(-1., 1.);
                let elev = 2.
                    + bank
                        * (2.7
                            + ramp
                                * (3.36
                                    + 1.22 * ripple
                                    + range * bowl
                                    + noise * (0.71 + 5. * bowl)));
                g.h.push((10000. * elev).round() / 10000.);
            }
        }
        g
    }
    fn channel(&self, z: f64) -> f64 {
        131. + 24. * (0.054 * z + self.phase).sin() + 7. * (0.11 * z).cos()
    }
    fn sample(&self, x: f64, z: f64) -> (f64, f64) {
        let (u, v) = (x / PITCH, z / PITCH);
        let k = (v as usize) * (NX + 1) + u as usize;
        let [a, b, c, d] = [k, k + 1, k + NX + 2, k + NX + 1].map(|i| self.h[i]);
        let (u, v) = (u.fract(), v.fract());
        let y = if u >= v {
            (1. - u) * a + (u - v) * b + v * c
        } else {
            (1. - v) * a + (v - u) * d + u * c
        };
        let grade = (a - b).hypot(b - c).max((a - d).hypot(d - c)) / PITCH;
        (y, grade)
    }
    fn emit(&self, out: &mut String) {
        write!(out, "hills = height_grid({NX},{NZ},{PITCH},1").unwrap();
        for row in self.h.as_chunks::<{ NX + 1 }>().0 {
            out.push_str("\n ");
            for x in row {
                write!(out, ",{x:.4}").unwrap();
            }
        }
        for j in 0..NZ {
            out.push_str("\n ");
            for i in 0..NX {
                let (x, z) = ((i as f64 + 0.5) * PITCH, (j as f64 + 0.5) * PITCH);
                let (y, slope) = self.sample(x, z);
                let slot = if y > 25. {
                    6
                } else if y < 4.69 {
                    5
                } else if slope > 0.81 || y > 16. {
                    4
                } else if y > 7.4 {
                    2
                } else {
                    3
                };
                write!(out, ",{slot}").unwrap();
            }
        }
        out.push_str(
            ")\nstream = box(85,2.114,219.998) | translate(131,2.443,110) | material(7)\n",
        );
    }
}
#[derive(Debug, PartialEq, Serialize)]
struct Stem {
    at: [f64; 3],
    variant: usize,
}
fn distribute(g: &Ground, root: &Stream, count: usize) -> Result<(Vec<Stem>, usize), String> {
    let mut sites = Vec::<Stem>::with_capacity(count);
    let mut bins = vec![Vec::<usize>::new(); BINS * BINS];
    let mut tries = 0;
    for i in 0..count {
        let mut rng = root.child(51, i);
        let mut form = root.child(52, i);
        'attempt: for _ in 0..4096 {
            tries += 1;
            let x = (rng.uniform(1.7, NX as f64 * PITCH - 1.7) * 10000.).round() / 10000.;
            let z = (rng.uniform(1.7, NZ as f64 * PITCH - 1.7) * 10000.).round() / 10000.;
            let (y, slope) = g.sample(x, z);
            let bank = (x - g.channel(z)).abs();
            if bank < 13. || y < 4.55 || y > 19. || slope > 0.64 {
                continue;
            }
            let (a, b) = ((x / R) as usize, (z / R) as usize);
            for j in b.saturating_sub(1)..=b + 1 {
                for k in a.saturating_sub(1)..=a + 1 {
                    for &m in &bins[j * BINS + k] {
                        let [u, _, v] = sites[m].at;
                        if (x - u).hypot(z - v) < R {
                            continue 'attempt;
                        }
                    }
                }
            }
            let warm = if bank < 21. {
                0.79
            } else {
                0.09 + 0.19 * ((x * 0.18).cos() + (z * 0.21).sin()).max(0.)
            };
            let variant = if form.uniform(0., 1.) < warm {
                6 + (form.next() % 3) as usize
            } else {
                (form.next() % 6) as usize
            };
            bins[b * BINS + a].push(i);
            sites.push(Stem {
                at: [x, y, z],
                variant,
            });
            break;
        }
        if sites.len() <= i {
            return Err(format!(
                "forest placement exhausted at tree {i} after 4096 attempts"
            ));
        }
    }
    Ok((sites, tries))
}
fn prototype(out: &mut String, k: usize) {
    let h = HEIGHT[k];
    let r = if k < 6 { h * 0.188 } else { h * 0.259 };
    let profile = if k < 6 {
        "0,-0.075,0.134,-0.075,0.134,0.23,1,0.202,0.492,0.449,0.847,0.417,0.33,0.668,0.613,0.621,0,1"
    } else {
        "0,-0.075,0.116,-0.075,0.116,0.32,0.62,0.366,1,0.584,0.886,0.819,0.482,0.973,0,1"
    };
    writeln!(
        out,
        "spruce{k} = revolve(7,{profile}) | scale({r:.6},{h},{r:.6}) | material({})",
        FINISH[k]
    )
    .unwrap();
}
pub fn forest(seed: u64, trees: usize) -> Result<(String, Value), String> {
    if trees > 2000 {
        return Err("forest supports 0..2000 trees".into());
    }
    let root = Stream(seed);
    let g = Ground::new(&root);
    let (sites, attempts) = distribute(&g, &root, trees)?;
    let mut out = format!("# Copper Run • forest seed {seed}, {trees} trees\n{PALETTE}\n");
    g.emit(&mut out);
    let mut counts = [0; KINDS];
    for (i, s) in sites.iter().enumerate() {
        let [x, y, z] = s.at;
        let k = s.variant;
        if counts[k] == 0 {
            prototype(&mut out, k);
        }
        counts[k] += 1;
        writeln!(out, "tree{i} = translate(spruce{k},{x:.4},{y:.6},{z:.4})").unwrap();
    }
    let report = json!({"preset":"forest","seed":seed,"trees":trees,"prototype_counts":counts,"attempts":attempts,"min_spacing_m":R,"sites":sites});
    Ok((out, report))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spacing_and_prefix() {
        for seed in [0, 1, 47, 695, u64::MAX] {
            let root = Stream(seed);
            let g = Ground::new(&root);
            for j in 0..NZ {
                let submerged =
                    |i: usize| g.h[j * (NX + 1) + i] < 3.5 && g.h[(j + 1) * (NX + 1) + i] < 3.5;
                assert!((0..NX).any(|i| submerged(i) && submerged(i + 1)));
            }
            let (v, _) = distribute(&g, &root, 2000).unwrap();
            assert_eq!(&v[..100], &distribute(&g, &root, 100).unwrap().0);
            for (i, t) in v.iter().enumerate() {
                let [x, y, z] = t.at;
                assert_eq!(g.sample(x, z).0, y);
                for s in &v[..i] {
                    assert!((x - s.at[0]).hypot(z - s.at[2]) >= R);
                }
            }
        }
        assert!(forest(2001, 2001).is_err());
    }
}
