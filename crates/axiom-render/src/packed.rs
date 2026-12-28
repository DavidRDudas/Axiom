//! Explicit float4 layout for native GPU preview. Shared preprocessing and fit.
use super::*;
pub struct Scene {
    tree: Tree,
    palette: Palette,
    center: V,
    scale: f64,
    ground: f64,
    half_extent: Option<V>,
}
pub type Row = [f32; 4];
fn row(v: V, w: f64) -> Row {
    v.as_vec3().extend(w as f32).to_array()
}
impl Scene {
    pub fn new(parts: &[Part], palette: &Palette, opts: &Settings) -> Result<Self, String> {
        Self::with_framing(parts, palette, opts, None)
    }
    pub fn with_framing(
        parts: &[Part],
        palette: &Palette,
        opts: &Settings,
        framing: Option<Bounds>,
    ) -> Result<Self, String> {
        let (tree, center, scale, ground) = prepare(parts, palette, opts, framing)?;
        if tree.tris.len() > 838860 {
            return Err("GPU triangle buffer exceeds 128 MiB".into());
        }
        let normalized_scale = scale as f32;
        if !normalized_scale.is_normal()
            || !center.as_vec3().is_finite()
            || tree.tris.iter().any(|t| {
                let area = t.u.as_vec3().cross(t.v.as_vec3());
                !area.is_finite() || area.dot(t.n.as_vec3()) <= 0.
            })
        {
            return Err("scene exceeds GPU f32 precision, use CPU render".into());
        }
        Ok(Self {
            tree,
            palette: palette.clone(),
            center,
            scale,
            ground,
            half_extent: framing.map(|b| b.size() * (0.5 / scale)),
        })
    }
    /// Vertex skinning changes triangle frames. Rebuild at the fixed camera scale.
    pub fn deformed_buffers(&self, parts: &[Part]) -> Result<(Vec<Row>, Vec<Row>), String> {
        let tree = Tree::build(parts, &self.palette, self.center, self.scale)?;
        if tree.tris.len() != self.tree.tris.len() || tree.nodes.len() != self.tree.nodes.len() {
            return Err("deformation changed GPU buffer sizes".into());
        }
        let frame = Self {
            tree,
            center: self.center,
            scale: self.scale,
            ground: self.ground,
            half_extent: self.half_extent,
            palette: Palette::new(),
        };
        let tris = frame.triangles();
        if !tris.iter().flatten().all(|v| v.is_finite())
            || frame
                .tree
                .tris
                .iter()
                .any(|t| t.u.as_vec3().cross(t.v.as_vec3()).dot(t.n.as_vec3()) <= 0.)
        {
            return Err("invalid deformed GPU triangle".into());
        }
        Ok((frame.nodes(), tris))
    }
    pub fn nodes(&self) -> Vec<Row> {
        self.tree
            .nodes
            .iter()
            .flat_map(|n| {
                [
                    row(
                        n.min - V::splat(1e-6),
                        if n.right == 0 {
                            n.start as f64
                        } else {
                            -(n.right as f64)
                        },
                    ),
                    row(n.max + V::splat(1e-6), n.end as f64),
                ]
            })
            .collect()
    }
    pub fn triangles(&self) -> Vec<Row> {
        self.tree
            .tris
            .iter()
            .flat_map(|t| {
                let m = t.surface;
                let [a, b, c] = t.normals;
                [
                    row(t.p, t.object.into()),
                    row(t.u, t.slot.into()),
                    row(t.v, m.roughness),
                    row(a, m.metallic),
                    row(b, m.emission),
                    row(c, m.glass.map_or(0., |g| g.ior)),
                    row(m.color, m.texture.map_or(0., |p| p.kind as u32 as f64)),
                    m.texture.map_or([0.; 4], |p| row(p.second, p.scale_m)),
                    m.glass.map_or([0.; 4], |g| row(g.tint, g.distance_m)),
                    row(t.n, 0.),
                ]
            })
            .collect()
    }
    /// Refit the original triangle order and hierarchy without accumulating pose error.
    /// Normalization, camera and floor stay fixed throughout playback.
    pub fn pose_buffers(
        &self,
        poses: &[axiom_geometry::Transform],
    ) -> Result<(Vec<Row>, Vec<Row>), String> {
        let mut nodes = self.nodes();
        let mut tris = self.triangles();
        let xyz = |a: Row| V::new(a[0] as f64, a[1] as f64, a[2] as f64);
        for (t, rows) in self.tree.tris.iter().zip(tris.as_chunks_mut::<10>().0) {
            let x = poses
                .get(t.object as usize - 1)
                .ok_or("missing pose transform")?;
            if *x == axiom_geometry::Transform::IDENTITY {
                continue;
            }
            let p = (x.transform_point3(self.center + t.p * self.scale) - self.center) / self.scale;
            rows[0] = row(p, t.object.into());
            for (i, v) in [
                (1, t.u),
                (2, t.v),
                (3, t.normals[0]),
                (4, t.normals[1]),
                (5, t.normals[2]),
                (9, t.n),
            ] {
                rows[i] = row(x.transform_vector3(v), rows[i][3] as f64);
            }
            if !rows.iter().flatten().all(|n| n.is_finite())
                || xyz(rows[1]).cross(xyz(rows[2])).dot(xyz(rows[9])) <= 0.
            {
                return Err("invalid animated GPU triangle".into());
            }
        }
        // Median splits store both children after the parent. Enclose the uploaded f32
        // triangles, padding only leaves. Internal nodes are unions of padded children.
        for (i, n) in self.tree.nodes.iter().enumerate().rev() {
            let (lo, hi) = if n.right != 0 {
                let a = 2 * (i + 1);
                let b = 2 * n.right;
                (
                    xyz(nodes[a]).min(xyz(nodes[b])),
                    xyz(nodes[a + 1]).max(xyz(nodes[b + 1])),
                )
            } else {
                let (mut lo, mut hi) = (V::INFINITY, V::NEG_INFINITY);
                for k in n.start..n.end {
                    let p = xyz(tris[10 * k]);
                    let q = p + xyz(tris[10 * k + 1]);
                    let r = p + xyz(tris[10 * k + 2]);
                    lo = lo.min(p).min(q).min(r);
                    hi = hi.max(p).max(q).max(r);
                }
                let pad = V::splat(1e-6 * lo.abs().max(hi.abs()).max_element().max(1.));
                (lo - pad, hi + pad)
            };
            nodes[i * 2] = row(lo, nodes[i * 2][3] as f64);
            nodes[i * 2 + 1] = row(hi, nodes[i * 2 + 1][3] as f64);
        }
        Ok((nodes, tris))
    }
    pub fn camera(
        &self,
        o: &Settings,
        zoom: f32,
        pan: [f32; 2],
        wire: bool,
        srgb: bool,
    ) -> [Row; 20] {
        let mut data = [[0.; 4]; 20];
        data[0] = [
            o.width as f32,
            o.height as f32,
            o.pass as u32 as f32,
            o.exposure as f32,
        ];
        data[1] = row(self.center, self.scale);
        data[2] = [
            self.ground as f32,
            f32::from(o.floor),
            o.studio as f32,
            f32::from(o.quad),
        ];
        data[3] = [f32::from(wire), f32::from(srgb), o.samples as f32, 0.];
        for (i, (az, el)) in [(o.azimuth, o.elevation), (0., 0.), (90., 0.), (0., 90.)]
            .into_iter()
            .enumerate()
        {
            if i > 0 && !o.quad {
                break;
            }
            let fit = Camera::fit(
                &self.tree,
                az,
                el,
                o.width as f64 / o.height as f64,
                o.fov,
                self.half_extent,
            );
            data[4 + i * 4..8 + i * 4].copy_from_slice(&fit.basis(zoom, pan));
        }
        data
    }
}
