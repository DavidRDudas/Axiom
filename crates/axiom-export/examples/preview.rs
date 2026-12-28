//! Visual regression aid for Axiom's static, world-coordinate GLBs.
//! An orthographic depth buffer with diagnostic clay shading, no material import.
use axiom_geometry::{Point as V, Point2 as P};
use std::{env, fs::File};

const N: usize = 1800;
const SS: usize = 3;

struct Camera {
    x: V,
    y: V,
    z: V,
    scale: f64,
    center: V,
}
impl Camera {
    fn fit(points: &[V], direction: V, fill: f64) -> Self {
        let z = direction.normalize();
        let x = V::Y.cross(z).normalize();
        let y = z.cross(x);
        let mut c = Self {
            x,
            y,
            z,
            scale: 1.,
            center: V::ZERO,
        };
        let mut lo = V::splat(f64::MAX);
        let mut hi = -lo;
        for &p in points {
            let q = c.project(p);
            lo = lo.min(q);
            hi = hi.max(q);
        }
        let mid = (lo + hi) * 0.5;
        c.center = mid.x * x + mid.y * y + mid.z * z;
        c.scale = N as f64 * fill / (hi - lo).x.max((hi - lo).y);
        c
    }
    fn project(&self, p: V) -> V {
        let p = p - self.center;
        V::new(p.dot(self.x), p.dot(self.y), p.dot(self.z)) * self.scale
    }
    fn screen(&self, p: V) -> V {
        self.project(p) + V::new(0.5, 0.5, 0.) * N as f64
    }
}

fn raster(
    camera: &Camera,
    points: &[V],
    faces: &[[usize; 3]],
    mut write: impl FnMut(usize, usize, V),
) -> Vec<f64> {
    let projected: Vec<_> = points.iter().map(|&p| camera.screen(p)).collect();
    let mut depth = vec![f64::NEG_INFINITY; N * N];
    for (id, face) in faces.iter().enumerate() {
        let [a, b, c] = face.map(|i| projected[i]);
        let area = (b - a).cross(c - a).z;
        if area <= 0. {
            continue;
        }
        let lo = a.min(b).min(c);
        let hi = a.max(b).max(c);
        for y in lo.y as usize..=N.saturating_sub(1).min(hi.y as usize) {
            for x in lo.x as usize..=N.saturating_sub(1).min(hi.x as usize) {
                let p = P::new(x as f64 + 0.5, y as f64 + 0.5) - a.truncate();
                let v = p.perp_dot((c - a).truncate()) / area;
                let w = (b - a).truncate().perp_dot(p) / area;
                let u = 1. - v - w;
                if u.min(v).min(w) < -1e-10 {
                    continue;
                }
                let z = a.z * u + b.z * v + c.z * w;
                let k = x + N * y;
                if z > depth[k] {
                    depth[k] = z;
                    write(k, id, V::new(u, v, w));
                }
            }
        }
    }
    depth
}

fn image(points: &[V], faces: &[[usize; 3]], colors_by_face: &[V]) -> Vec<u8> {
    let view = Camera::fit(points, V::new(-0.38, 0.44, 1.), 0.78);
    let sun = Camera::fit(points, V::new(-0.9, 1.5, 0.65), 0.88);
    let shade = raster(&sun, points, faces, |_, _, _| {});
    let shadow = |p: V, r: i32| {
        let q = sun.screen(p);
        let mut blocked = 0;
        for i in -2..=2 {
            for j in -2..=2 {
                let x = (q.x as i32 + i * r) as usize;
                let y = (q.y as i32 + j * r) as usize;
                if x < N && y < N && shade[x + N * y] > q.z + 3. + r as f64 {
                    blocked += 1;
                }
            }
        }
        blocked as f64 / 25.
    };
    let mut normals = vec![V::ZERO; points.len()];
    let mut flat = Vec::new();
    for f in faces {
        let [a, b, c] = f.map(|i| points[i]);
        let n = (b - a).cross(c - a).normalize();
        flat.push(n);
        for i in 0..3 {
            let p = points[f[i]];
            let a = points[f[(i + 1) % 3]] - p;
            let b = points[f[(i + 2) % 3]] - p;
            normals[f[i]] += n * a.cross(b).length().atan2(a.dot(b));
        }
    }
    for n in &mut normals {
        *n = n.normalize_or_zero();
    }
    let ground = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let mut colors = vec![[0u8; 3]; N * N];
    let rgb = |v: V| v.to_array().map(|c| (255. * c.clamp(0., 1.).sqrt()) as u8);
    let z = raster(&view, points, faces, |k, id, weights| {
        let f = faces[id];
        let interp = |[a, b, c]: [V; 3]| a * weights.x + b * weights.y + c * weights.z;
        let p = interp(f.map(|i| points[i]));
        let n = interp(f.map(|i| {
            if normals[i].dot(flat[id]) < 0.78 {
                flat[id]
            } else {
                normals[i]
            }
        }))
        .normalize();
        let direct = 1. - shadow(p, 1);
        let diffuse = 0.29 + 0.16 * n.y + 0.64 * n.dot(sun.z).max(0.) * direct;
        let highlight = n.dot((sun.z + view.z).normalize()).max(0.).powi(55) * direct;
        let rim = (1. - n.dot(view.z).max(0.)).powi(4);
        colors[k] = rgb(colors_by_face[id] * diffuse + V::splat(0.42 * highlight + 0.16 * rim));
    });
    let mut out = Vec::new();
    for y in (0..N / SS).rev() {
        for x in 0..N / SS {
            let mut total = [0usize; 3];
            let p = view.center
                + (view.x * ((x * SS) as f64 - N as f64 / 2.)
                    + view.y * ((y * SS) as f64 - N as f64 / 2.))
                    / view.scale;
            let g = p + view.z * ((ground - p.y) / view.z.y);
            let bg = rgb(V::new(0.92, 0.89, 0.83) * (0.96 - 0.23 * shadow(g, 9)));
            for i in 0..SS {
                for j in 0..SS {
                    let k = x * SS + i + (y * SS + j) * N;
                    let color = if z[k].is_finite() { colors[k] } else { bg };
                    for c in 0..3 {
                        total[c] += color[c] as usize;
                    }
                }
            }
            out.extend(total.map(|x| (x / (SS * SS)) as u8));
        }
    }
    out
}

fn main() {
    let args = env::args().collect::<Vec<_>>();
    let glb = gltf::Gltf::open(&args[1]).unwrap();
    let mut points = vec![];
    let mut faces = vec![];
    let mut colors = vec![];
    for node in glb.default_scene().unwrap().nodes() {
        assert_eq!(
            node.transform().matrix(),
            [
                [1., 0., 0., 0.],
                [0., 1., 0., 0.],
                [0., 0., 1., 0.],
                [0., 0., 0., 1.]
            ]
        );
        for prim in node.mesh().unwrap().primitives() {
            let reader = prim.reader(|_| glb.blob.as_deref());
            let base = points.len();
            points.extend(
                reader
                    .read_positions()
                    .unwrap()
                    .map(|p| V::from_array(p.map(f64::from))),
            );
            let ids = reader
                .read_indices()
                .unwrap()
                .into_u32()
                .collect::<Vec<_>>();
            let material = prim.material();
            let [r, g, b, _] = material.pbr_metallic_roughness().base_color_factor();
            let base_color = if material.index().is_some() {
                V::new(r.into(), g.into(), b.into())
            } else {
                V::new(0.12, 0.47, 0.46)
            };
            colors.extend(std::iter::repeat_n(base_color, ids.len() / 3));
            faces.extend(
                ids.as_chunks::<3>()
                    .0
                    .iter()
                    .map(|f| f.map(|i| i as usize + base)),
            );
        }
    }
    let pixels = image(&points, &faces, &colors);
    let mut encoder = png::Encoder::new(
        File::create_new(&args[2]).unwrap(),
        (N / SS) as u32,
        (N / SS) as u32,
    );
    encoder.set_color(png::ColorType::Rgb);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&pixels)
        .unwrap();
}

#[test]
fn projected_triangle_depth() {
    let p = [V::ZERO, V::X, V::Y];
    let view = Camera::fit(&p, V::Z, 0.5);
    let z = raster(&view, &p, &[[0, 1, 2]], |_, _, _| {});
    assert!(z[N * N / 3 + N / 3].is_finite());
    assert!(!z[0].is_finite());
    assert_eq!(z.iter().filter(|v| v.is_finite()).count(), 900 * 901 / 2);
}
