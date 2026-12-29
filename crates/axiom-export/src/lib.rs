//! Portable export of evaluated triangle meshes.
mod stl;
pub use stl::stl;

pub const GLB_MAGIC: &[u8; 4] = b"glTF";
use axiom_geometry::{Bounds, FaceLabel, MAX_TRIANGLES, Part, Point, Result};
use serde::{Serialize, Serializer, ser::SerializeMap};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

pub struct Encoded {
    pub bytes: Vec<u8>,
    pub max_position_error_m: f64,
}

fn validate(parts: &[Part]) -> Result<()> {
    let mut names = BTreeSet::new();
    let mut total = 0;
    if parts.is_empty() {
        return Err("nothing to export".into());
    }
    for part in parts {
        if part.name.is_empty()
            || !part
                .name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || !names.insert(&part.name)
        {
            return Err("use distinct ASCII alphanumeric or underscore part names".into());
        }
        total += part.mesh.triangles().len();
        if total > MAX_TRIANGLES {
            return Err("scene exceeds triangle budget".into());
        }
        if !part.mesh.inspect().passes_basic_checks {
            return Err(format!("{} fails basic mesh validation", part.name));
        }
        part.mesh.check_intersections()?;
    }
    Ok(())
}

pub fn obj(parts: &[Part]) -> Result<Encoded> {
    validate(parts)?;
    let mut text = String::from("# Axiom | metres | Y up\n");
    let mut base = 1;
    for part in parts {
        writeln!(text, "o {}", part.name).unwrap();
        for p in part.mesh.positions() {
            writeln!(text, "v {} {} {}", p.x, p.y, p.z).unwrap();
        }
        for [a, b, c] in part.mesh.triangles() {
            writeln!(text, "f {} {} {}", a + base, b + base, c + base).unwrap();
        }
        base += part.mesh.positions().len() as u32;
    }
    Ok(Encoded {
        bytes: text.into_bytes(),
        max_position_error_m: 0.,
    })
}

fn normal(v: &[Point], ids: [u32; 3]) -> Point {
    let [a, b, c] = ids.map(|i| v[i as usize]);
    (b - a).cross(c - a)
}

// Stream the attribution rows directly from the mesh. In particular, never
// materialize a second tree of owned JSON arrays for the per-face history.
struct FaceRows<'a> {
    labels: &'a [FaceLabel],
    sources: BTreeMap<&'a str, usize>,
}
struct Rows<'a>(&'a FaceRows<'a>);
impl Serialize for Rows<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_seq(self.0.labels.iter().map(|l| {
            (
                self.0.sources[l.source.as_ref()],
                l.face,
                l.material,
                &l.other_faces,
            )
        }))
    }
}
impl Serialize for FaceRows<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(2))?;
        map.serialize_entry("axiomFaces", &Rows(self))?;
        map.serialize_entry("axiomSources", &self.sources)?;
        map.end()
    }
}
// Keep keys in the same order as the original sorted JSON maps. The fixed
// glTF records borrow names and serialize directly, including absent fields.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct View {
    buffer: usize,
    byte_length: usize,
    byte_offset: usize,
    target: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Accessor {
    buffer_view: usize,
    component_type: u32,
    count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    max: Option<Point>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min: Option<Point>,
    #[serde(rename = "type")]
    shape: &'static str,
}

#[derive(Serialize)]
struct Node<'a> {
    mesh: usize,
    name: &'a str,
}

#[derive(Serialize)]
struct Attributes {
    #[serde(rename = "POSITION")]
    position: usize,
}

#[derive(Serialize)]
struct Primitive {
    attributes: Attributes,
    indices: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    material: Option<usize>,
    mode: u32,
}

#[derive(Serialize)]
struct Asset {
    generator: &'static str,
    version: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Buffer {
    byte_length: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Extras {
    max_position_error_meters: f64,
}

#[derive(Serialize)]
struct Scene {
    nodes: NodeIndices,
}

struct NodeIndices(usize);
impl Serialize for NodeIndices {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_seq(0..self.0)
    }
}

#[derive(Serialize)]
struct MeshDoc<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    extras: Option<FaceRows<'a>>,
    name: &'a str,
    primitives: [Primitive; 1],
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Document<'a> {
    accessors: Vec<Accessor>,
    asset: Asset,
    buffer_views: Vec<View>,
    buffers: [Buffer; 1],
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    extensions_used: BTreeSet<String>,
    extras: Extras,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    materials: Vec<Value>,
    meshes: Vec<MeshDoc<'a>>,
    nodes: Vec<Node<'a>>,
    scene: usize,
    scenes: [Scene; 1],
}

pub fn glb(parts: &[Part]) -> Result<Encoded> {
    glb_with_finishes(parts, &Default::default())
}
pub fn glb_with_finishes(parts: &[Part], palette: &axiom_geometry::Palette) -> Result<Encoded> {
    if !palette.values().all(axiom_geometry::Surface::valid) {
        return Err("invalid PBR parameters".into());
    }
    validate(parts)?;
    let mut bin_len = 0usize;
    let mut views = Vec::with_capacity(2 * parts.len());
    let mut accessors = Vec::with_capacity(2 * parts.len());
    let mut nodes = Vec::with_capacity(parts.len());
    let mut meshes = Vec::with_capacity(parts.len());
    let mut error = 0_f64;
    let mut materials = vec![];
    let mut slots = std::collections::BTreeMap::new();
    for (i, part) in parts.iter().enumerate() {
        let m = &part.mesh;
        let p0 = bin_len;
        // Keep exact coordinates borrowed. If conversion changes any vertex,
        // copy the exact prefix once and validate the full decoded mesh below.
        let mut converted: Option<Vec<Point>> = None;
        for (index, &p) in m.positions().iter().enumerate() {
            let q = p.as_vec3();
            if !q.is_finite() {
                return Err(format!("{} exceeds GLB range", part.name));
            }
            let decoded = q.as_dvec3();
            if decoded != p {
                error = error.max(p.distance(decoded));
                converted.get_or_insert_with(|| {
                    let mut out = Vec::with_capacity(m.positions().len());
                    out.extend_from_slice(&m.positions()[..index]);
                    out
                });
            }
            if let Some(out) = &mut converted {
                out.push(decoded);
            }
        }
        let rounded = converted.as_deref().unwrap_or_else(|| m.positions());
        let Bounds { min, max } = Bounds::of(rounded).unwrap();
        let i0 = p0 + 12 * m.positions().len();
        for (id, &face) in m.triangles().iter().enumerate() {
            if normal(rounded, face).dot(normal(m.positions(), face)) <= 0. {
                return Err(format!(
                    "{} triangle {id} collapses or flips at f32 precision, recenter or use OBJ",
                    part.name
                ));
            }
        }
        bin_len = i0 + 12 * m.triangles().len();
        // Identical decoded coordinates already passed validate(). Preserve the
        // verified indexing, but repeat every geometric check even for one changed vertex.
        if let Some(rounded) = converted {
            let reduced = m.with_positions(rounded)?;
            reduced.check_intersections()?;
            if !reduced.inspect().passes_basic_checks {
                return Err(format!(
                    "{} fails validation after conversion to f32",
                    part.name
                ));
            }
        }
        views.push(View {
            buffer: 0,
            byte_offset: p0,
            byte_length: i0 - p0,
            target: 34962,
        });
        views.push(View {
            buffer: 0,
            byte_offset: i0,
            byte_length: bin_len - i0,
            target: 34963,
        });
        accessors.push(Accessor {
            buffer_view: 2 * i,
            component_type: 5126,
            count: m.positions().len(),
            shape: "VEC3",
            min: Some(min),
            max: Some(max),
        });
        accessors.push(Accessor {
            buffer_view: 2 * i + 1,
            component_type: 5125,
            count: 3 * m.triangles().len(),
            shape: "SCALAR",
            min: None,
            max: None,
        });
        nodes.push(Node {
            name: &part.name,
            mesh: i,
        });
        let mut mesh = MeshDoc {
            extras: None,
            name: &part.name,
            primitives: [Primitive {
                attributes: Attributes { position: 2 * i },
                indices: 2 * i + 1,
                material: None,
                mode: 4,
            }],
        };
        if let Some(labels) = m.labels() {
            let slot = labels[0].material;
            if (slot > 0 || palette.contains_key(&slot))
                && labels.iter().all(|l| l.material == slot)
            {
                let idx=slots.entry(slot).or_insert_with(||{
                    let s=palette.get(&slot).copied().unwrap_or_else(||axiom_geometry::Surface::swatch(slot));
                    let mut material=json!({"name":format!("slot_{slot}"),"pbrMetallicRoughness":{"baseColorFactor":s.color.extend(1.).to_array(),"metallicFactor":s.metallic,"roughnessFactor":s.roughness}});
                    if s.emission>0. {
                        material["emissiveFactor"]=json!((s.color*s.emission.min(1.)).to_array());
                        if s.emission>1. {material["extensions"]=json!({"KHR_materials_emissive_strength":{"emissiveStrength":s.emission}});}
                    }
                    if let Some(g)=s.glass {
                        material["extensions"]=json!({
                            "KHR_materials_ior":{"ior":g.ior},
                            "KHR_materials_transmission":{"transmissionFactor":1.0},
                            "KHR_materials_volume":{"thicknessFactor":g.distance_m,"attenuationDistance":g.distance_m,"attenuationColor":g.tint}
                        });
                    }
                    if let Some(pattern)=s.texture {material["extras"]=json!({"axiomPattern":pattern});}
                    materials.push(material);
                    materials.len()-1
                });
                mesh.primitives[0].material = Some(*idx);
            }
            let mut sources = BTreeMap::new();
            for label in labels {
                let next = sources.len();
                sources.entry(label.source.as_ref()).or_insert(next);
            }
            mesh.extras = Some(FaceRows { labels, sources });
        }
        meshes.push(mesh);
    }
    let extensions_used = materials
        .iter()
        .filter_map(|m| m.get("extensions")?.as_object())
        .flat_map(|obj| obj.keys().cloned())
        .collect();
    let doc = Document {
        accessors,
        asset: Asset {
            version: "2.0",
            generator: concat!("Axiom ", env!("CARGO_PKG_VERSION")),
        },
        buffer_views: views,
        buffers: [Buffer {
            byte_length: bin_len,
        }],
        extensions_used,
        extras: Extras {
            max_position_error_meters: error,
        },
        materials,
        meshes,
        nodes,
        scene: 0,
        scenes: [Scene {
            nodes: NodeIndices(parts.len()),
        }],
    };
    // Reserve the framing, write JSON once, then append BIN directly to the
    // same output buffer after all rounded geometry has passed validation.
    let mut bytes = Vec::with_capacity(bin_len + 1024);
    bytes.resize(20, 0);
    serde_json::to_writer(&mut bytes, &doc).map_err(|e| e.to_string())?;
    drop(doc);
    bytes.resize(bytes.len().next_multiple_of(4), b' ');
    let len = u32::try_from(bytes.len() + 8 + bin_len).map_err(|_| "GLB exceeds 4 GiB")?;
    let json_len = (bytes.len() - 20) as u32;
    bytes[..4].copy_from_slice(GLB_MAGIC);
    bytes[4..8].copy_from_slice(&2u32.to_le_bytes());
    bytes[8..12].copy_from_slice(&len.to_le_bytes());
    bytes[12..16].copy_from_slice(&json_len.to_le_bytes());
    bytes[16..20].copy_from_slice(b"JSON");
    bytes.reserve_exact(8 + bin_len);
    bytes.extend((bin_len as u32).to_le_bytes());
    bytes.extend(b"BIN\0");
    for part in parts {
        for p in part.mesh.positions() {
            for x in p.as_vec3().to_array() {
                bytes.extend(x.to_le_bytes());
            }
        }
        for &i in part.mesh.triangles().iter().flatten() {
            bytes.extend(i.to_le_bytes());
        }
    }
    Ok(Encoded {
        bytes,
        max_position_error_m: error,
    })
}
