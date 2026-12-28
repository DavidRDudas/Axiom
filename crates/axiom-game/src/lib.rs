//! Bounded offline assets for real-time engines.
use axiom_geometry::{
    Bounds, Bvh, Mesh, Palette, Part, Point as V, Point2 as U, Result, Surface, Triangle as Tri,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

fn slot(m: &Mesh, i: usize) -> u32 {
    m.labels().map_or(0, |l| l[i].material)
}
fn normal([a, b, c]: [V; 3]) -> V {
    (b - a).cross(c - a).normalize_or_zero()
}
fn edges([a, b, c]: Tri) -> [(u32, u32); 3] {
    [(a, b), (b, c), (c, a)]
}
fn key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}
mod bake;
mod collision;
mod reduce;
mod uv;
pub use collision::Collision;
mod glb;
pub use axiom_motion as motion;

#[derive(Clone, Debug)]
pub struct Options {
    pub triangles: usize,
    pub max_error_m: Option<f64>,
    pub lods: usize,
    pub textures: usize,
    pub ao: usize,
    pub collision: Collision,
    pub pivot: String,
    pub sockets: Vec<(String, String)>,
    pub instances: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            triangles: 12000,
            max_error_m: None,
            lods: 3,
            textures: 512,
            ao: 8,
            collision: Collision::Convex,
            pivot: "base".into(),
            sockets: vec![],
            instances: false,
        }
    }
}
pub struct Asset {
    pub bytes: Vec<u8>,
    pub report: Value,
}
pub const SPEC: &str = "axiom build FILE.ax --target game --out FILE.glb [--set key=value] [--json]
--triangles 12000   hard cap on LOD0 including instances (4..1000000)
--max-error-mm N    optional positive cap for sampled bidirectional errors at every level
--lods 3            1..6 scenes, halve target until features prevent reduction
--textures 512      power of two 64..2048, PNG base color, tangent normal, packed ORM
--ao 8              0..32 cosine rays per occupied texel, 0 disables occlusion
--collision convex  none | box | convex | compound | mesh (static)
--pivot base        base | center | origin | part name (bounds center)
--socket name=part  add an attachment point at a part center, repeatable
--instances         reuse translations with matching topology and materials. Shared source bake.
--motion FILE.json  hinges, sliders and weighted skins (omit --instances for skins). Visual nodes only, sockets and collision stay static.
Linkage clips protect pin and bore surfaces. Use --max-error-mm to bound sampled deviations elsewhere.
The first GLB scene is LOD0. Read extras.axiom for profiles, sockets and scene indices.";
fn size(parts: &[Part]) -> usize {
    parts.iter().map(|p| p.mesh.triangles().len()).sum()
}
fn center(p: &Part) -> V {
    let b = p.mesh.bounds().unwrap();
    (b.min + b.max) * 0.5
}

fn validate(m: &Mesh) -> Result<()> {
    if !m.inspect().passes_basic_checks {
        return Err("asset requires nonempty closed solids".into());
    }
    m.check_intersections()
}
fn rounded(m: &Mesh, pivot: V, by: V) -> Result<Mesh> {
    let pts = m
        .positions()
        .iter()
        .map(|&p| ((p - pivot).as_vec3() + by.as_vec3()).as_dvec3() + pivot)
        .collect();
    let out = Mesh::new(pts, m.triangles().to_vec())?;
    for i in 0..m.triangles().len() {
        if normal(out.triangle_points(i)).dot(normal(m.triangle_points(i))) <= 0. {
            return Err(format!(
                "triangle {i} collapses or flips at runtime precision"
            ));
        }
    }
    validate(&out)?;
    Ok(out)
}

fn probes(source: &Mesh, target: &Mesh) -> (f64, usize) {
    let index = Bvh::new(target);
    let mut max = 0f64;
    let mut samples = 0;
    let step = source.triangles().len().div_ceil(4096);
    for i in (0..source.triangles().len()).step_by(step) {
        let [a, b, c] = source.triangle_points(i);
        for p in [a, b, c, (a + b + c) / 3.] {
            max = max.max(index.nearest_surface(p).unwrap().0.distance(p));
            samples += 1;
        }
    }
    (max, samples)
}

fn instances(parts: &[Part], on: bool) -> (Vec<Part>, Vec<(usize, V)>) {
    let mut unique: Vec<Part> = vec![];
    let mut refs = vec![];
    for p in parts {
        let m = &p.mesh;
        let same = on
            .then(|| {
                unique.iter().position(|q| {
                    let b = &q.mesh;
                    if m.triangles() != b.triangles() || m.positions().len() != b.positions().len()
                    {
                        return false;
                    }
                    let d = m.positions()[0] - b.positions()[0];
                    (0..m.triangles().len()).all(|i| slot(m, i) == slot(b, i))
                        && m.positions().iter().zip(b.positions()).all(|(&x, &y)| {
                            (x - d).as_vec3() == y.as_vec3() || (y + d).as_vec3() == x.as_vec3()
                        })
                })
            })
            .flatten();
        if let Some(i) = same {
            refs.push((i, m.positions()[0] - unique[i].mesh.positions()[0]));
        } else {
            refs.push((unique.len(), V::ZERO));
            unique.push(p.clone());
        }
    }
    (unique, refs)
}
pub fn build(parts: &[Part], palette: &Palette, options: &Options) -> Result<Asset> {
    build_checked(parts, palette, options, |_| Ok(()))
}
/// The callback sees each welded LOD after runtime rounding, in authoring coordinates.
pub fn build_checked(
    parts: &[Part],
    palette: &Palette,
    opt: &Options,
    check: impl Fn(&[Part]) -> Result<()>,
) -> Result<Asset> {
    build_with_motion(parts, palette, opt, None, check)
}
/// Compile optional rigid rotation tracks into all visual levels. The callback checks the rest pose.
pub fn build_with_motion(
    parts: &[Part],
    palette: &Palette,
    opt: &Options,
    clip: Option<&motion::Clip>,
    check: impl Fn(&[Part]) -> Result<()>,
) -> Result<Asset> {
    if !(4..=1_000_000).contains(&opt.triangles)
        || !(1..=6).contains(&opt.lods)
        || !(64..=2048).contains(&opt.textures)
        || !opt.textures.is_power_of_two()
        || opt.ao > 32
        || opt.max_error_m.is_some_and(|x| !x.is_finite() || x <= 0.)
    {
        return Err(SPEC.into());
    }
    if parts.is_empty()
        || parts.len() > 2048
        || size(parts) > 1_000_000
        || opt.sockets.len() > 128
        || !palette.values().all(Surface::valid)
    {
        return Err("invalid asset, maximum 2048 parts, 1M faces, 128 sockets".into());
    }
    let mut names = std::collections::BTreeSet::new();
    let valid_name = |s: &str| {
        !s.is_empty() && s.len() <= 256 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    };
    for p in parts {
        if !valid_name(&p.name) || !names.insert(p.name.clone()) {
            return Err("invalid or duplicate mesh name".into());
        }
        validate(&p.mesh)?;
    }
    if opt.triangles < 4 * parts.len() {
        return Err("triangle budget too small for closed parts".into());
    }
    let (mut lo, mut hi) = (V::INFINITY, V::NEG_INFINITY);
    for b in parts.iter().filter_map(|p| p.mesh.bounds()) {
        lo = lo.min(b.min);
        hi = hi.max(b.max);
    }
    let lookup = |id: &str| {
        parts
            .iter()
            .find(|p| p.name == id)
            .map(center)
            .ok_or_else(|| format!("unknown part '{id}'"))
    };
    let mid = (lo + hi) * 0.5;
    let pivot = match opt.pivot.as_str() {
        "center" => mid,
        "base" => V::new(mid.x, lo.y, mid.z),
        "origin" => V::ZERO,
        s => lookup(s)?,
    };
    let mut sockets = BTreeMap::new();
    for (name, part) in &opt.sockets {
        if !valid_name(name) || !names.insert(name.clone()) {
            return Err("duplicate or invalid socket name".into());
        }
        sockets.insert(name.clone(), (lookup(part)? - pivot).as_vec3().to_array());
    }
    let bound = clip.map(|c| c.bind(parts)).transpose()?;
    if bound
        .as_ref()
        .is_some_and(|b| b.joints().iter().any(|t| sockets.contains_key(&t.name)))
    {
        return Err("motion joint duplicates a socket name".into());
    }
    if opt.instances && bound.as_ref().is_some_and(|tl| tl.has_skins()) {
        return Err("skinned builds require unique meshes, omit --instances".into());
    }
    let mut writer = glb::Writer::default();
    let guards = clip.map(|c| reduce::guards(parts, c)).unwrap_or_default();
    let mut levels = vec![];
    let mut current = parts.to_vec();
    let mut total = 0;
    let mut target = opt.triangles;
    for level in 0..opt.lods {
        let next = reduce::level(&current, parts, target, opt.max_error_m, &guards)?;
        let n = size(&next);
        if level == 0 && n > target {
            return Err(format!(
                "protected features or error limits require {n} triangles with this simplifier, exceeds --triangles {target}"
            ));
        }
        if level > 0 && n == size(&current) {
            break;
        }
        total += n;
        if total > 2_000_000 {
            return Err("LOD chain exceeds 2M triangles".into());
        }
        let (unique, refs) = instances(&next, opt.instances);
        let mut assigned = vec![false; unique.len()];
        let mut source = unique.clone();
        let mut rounded_parts = Vec::with_capacity(parts.len());
        let (mut worst_fwd, mut worst_rev) = ("", "");
        let (mut fwd, mut rev, mut samples) = (0f64, 0f64, 0);
        for (i, &(id, by)) in refs.iter().enumerate() {
            let m = rounded(&unique[id].mesh, pivot, by)
                .map_err(|e| format!("LOD{level} {}: {e}", parts[i].name))?;
            let (a, na) = probes(&m, &parts[i].mesh);
            let (b, nb) = probes(&parts[i].mesh, &m);
            if a > fwd {
                worst_fwd = &parts[i].name;
            }
            if b > rev {
                worst_rev = &parts[i].name;
            }
            fwd = fwd.max(a);
            rev = rev.max(b);
            samples += na + nb;
            if !assigned[id] {
                source[id] = parts[i].clone();
                assigned[id] = true;
            }
            rounded_parts.push(Part {
                name: parts[i].name.clone(),
                mesh: m,
            });
        }
        if opt.max_error_m.is_some_and(|cap| fwd.max(rev) > cap) {
            return Err(format!(
                "LOD{level} sampled deviation {} mm after f32 conversion exceeds --max-error-mm",
                fwd.max(rev) * 1000.
            ));
        }
        check(&rounded_parts).map_err(|e| format!("LOD{level} clearance: {e}"))?;

        let mut side = (opt.textures >> level).max(128).min(opt.textures);
        let atlas = loop {
            match uv::unwrap(&unique, side) {
                Ok(a) => break a,
                Err(e) if side < opt.textures && e.contains("do not fit") => side *= 2,
                Err(e) => return Err(format!("LOD{level}: {e}")),
            }
        };
        let bake = bake::bake(&unique, &source, palette, &atlas, side, opt.ao)?;
        let tex = writer.maps(level, &bake);
        let mut meshes = vec![];
        let mut vertices = 0;
        for (id, p) in unique.iter().enumerate() {
            let (index, count) = writer.visual(
                p,
                &atlas.faces[id],
                &bake.frames[id],
                palette,
                tex,
                (pivot, bound.as_ref().and_then(|tl| tl.skin(&p.name))),
            )?;
            meshes.push(index);
            vertices += count;
        }
        let mut nodes = vec![];
        for (i, &(id, by)) in refs.iter().enumerate() {
            nodes.push(writer.node(&parts[i].name, Some(meshes[id]), by));
        }
        for (name, &at) in &sockets {
            nodes.push(writer.node(name, None, glam::Vec3::from_array(at).as_dvec3()));
        }
        writer.scene(format!("LOD{level}"), nodes);
        levels.push(json!({"scene":level,"target":target,"triangles":n,"stored_triangles":size(&unique),"stored_vertices":vertices,"unique_meshes":unique.len(),
        "uv":atlas.report,"bake":bake.report,"probes":samples,"worst_lod_part":worst_fwd,"worst_source_part":worst_rev,"max_lod_to_source_sample_m":fwd,"max_source_to_lod_sample_m":rev}));
        current = next;
        target = (n / 2).max(4 * parts.len());
    }
    let proxies = collision::build(parts, opt.collision)?;
    let mut nodes = vec![];
    for p in &proxies {
        rounded(&p.mesh, pivot, V::ZERO).map_err(|e| format!("{}: {e}", p.name))?;
        let id = writer.proxy(p, pivot);
        nodes.push(writer.node(&p.name, Some(id), V::ZERO));
    }
    if !nodes.is_empty() {
        writer.scene("COLLISION".into(), nodes);
    }
    let mut report = json!({"version":1,"units":"metres","axis_up":"Y","source_triangles":size(parts),"triangle_budget":opt.triangles,
 "requested_lods":opt.lods,"levels":levels,"pivot_m":pivot.to_array(),"sockets_m":sockets,
 "collision":{"kind":opt.collision.name(),"pieces":proxies.len(),"triangles":size(&proxies),"scene":(!proxies.is_empty()).then_some(levels.len())},
 "instance_bake":opt.instances,"scene_policy":"LOD0 default, select one visual scene by distance. Collision is a separate physics input.",
 "limits":["Geometric deviations are sampled. Lower levels may stop at protected features.","Convex pieces can overlap and bridge voids. Triangle collision is for static bodies.",
 "Finite atlas padding. Check distant mip levels and small islands. Shared instances reuse the first placement bake.",
 "Glass volume thickness is a constant approximation. Engines vary in extension support."]});
    if let Some(cap) = opt.max_error_m {
        report["max_sample_error_m"] = json!(cap);
    }
    if let Some(clip) = bound {
        report["motion"] = writer.animate(&clip, levels.len(), pivot)?;
        if !guards.is_empty() {
            let locked: usize = parts
                .iter()
                .map(|p| {
                    p.mesh
                        .positions()
                        .iter()
                        .filter(|v| guards.iter().any(|g| g.contains(**v)))
                        .count()
                })
                .sum();
            report["motion"]["protection"] = json!({"pivot_count":guards.len(),"vertices_in_pin_envelopes":locked,"pin_radius_multiplier":1.2});
        }
    }
    let bytes = writer.encode(&report)?;
    Ok(Asset { bytes, report })
}
