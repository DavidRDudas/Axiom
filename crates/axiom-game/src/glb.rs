use super::*;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Writer {
    bin: Vec<u8>,
    scenes: Vec<Value>,
    nodes: Vec<Value>,
    meshes: Vec<Value>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    images: Vec<Value>,
    textures: Vec<Value>,
    materials: Vec<Value>,
    used: BTreeSet<String>,
    animation: Option<Value>,
    skins: Vec<Value>,
}
impl Writer {
    fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        let mut v = json!({"buffer":0,"byteOffset":self.bin.len(),"byteLength":bytes.len()});
        if let Some(t) = target {
            v["target"] = json!(t);
        }
        self.views.push(v);
        self.bin.extend_from_slice(bytes);
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        self.views.len() - 1
    }
    fn attr(&mut self, data: &[f32], width: usize, positions: bool) -> usize {
        let bytes: Vec<_> = data.iter().flat_map(|x| x.to_le_bytes()).collect();
        let view = self.view(&bytes, Some(34962));
        let mut val = json!({"bufferView":view,"componentType":5126,"count":data.len()/width,"type":format!("VEC{width}")});
        if positions {
            let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
            for a in data.as_chunks::<3>().0 {
                for k in 0..3 {
                    lo[k] = lo[k].min(a[k]);
                    hi[k] = hi[k].max(a[k]);
                }
            }
            val["min"] = json!(lo);
            val["max"] = json!(hi);
        }
        self.accessors.push(val);
        self.accessors.len() - 1
    }
    fn index(&mut self, data: &[u32]) -> usize {
        let small = data.iter().all(|i| *i < u16::MAX as u32);
        let bytes: Vec<_> = if small {
            data.iter()
                .flat_map(|x| (*x as u16).to_le_bytes())
                .collect()
        } else {
            data.iter().flat_map(|x| x.to_le_bytes()).collect()
        };
        let view = self.view(&bytes, Some(34963));
        self.accessors.push(json!({"bufferView":view,"componentType":if small{5123}else{5125},"count":data.len(),"type":"SCALAR"}));
        self.accessors.len() - 1
    }
    pub fn maps(&mut self, lod: usize, maps: &bake::Maps) -> usize {
        let base = self.images.len();
        for (bytes, tag) in
            maps.pngs
                .iter()
                .zip(["baseColor", "normal", "occlusionRoughnessMetallic"])
        {
            let view = self.view(bytes, None);
            let name = format!("LOD{lod}_{tag}");
            self.textures
                .push(json!({"name":name,"source":self.images.len(),"sampler":0}));
            self.images
                .push(json!({"bufferView":view,"mimeType":"image/png","name":name}));
        }
        base
    }
    fn material(&mut self, slot: u32, tex: usize, s: Surface) -> usize {
        let mut mat = json!({"name":format!("LOD{}_slot_{slot}",tex/3),
          "pbrMetallicRoughness":{"baseColorTexture":{"index":tex},"metallicRoughnessTexture":{"index":tex+2}},
          "normalTexture":{"index":tex+1},"occlusionTexture":{"index":tex+2}});
        if s.emission > 0. {
            mat["emissiveTexture"] = json!({"index":tex});
            mat["emissiveFactor"] = json!(V::splat(s.emission.min(1.)).to_array());
            if s.emission > 1. {
                mat["extensions"]["KHR_materials_emissive_strength"] =
                    json!({"emissiveStrength":s.emission});
            }
        }
        if let Some(g) = s.glass {
            mat["extensions"] = json!({"KHR_materials_transmission":{"transmissionFactor":1.0},
                "KHR_materials_ior":{"ior":g.ior},
                "KHR_materials_volume":{"attenuationColor":g.tint.to_array(),"attenuationDistance":g.distance_m,"thicknessFactor":1.0}});
        }
        if let Some(ext) = mat.get("extensions").and_then(Value::as_object) {
            self.used.extend(ext.keys().cloned());
        }
        self.materials.push(mat);
        self.materials.len() - 1
    }

    pub fn visual(
        &mut self,
        part: &Part,
        coords: &[uv::Face],
        frames: &[bake::Frame],
        palette: &Palette,
        tex: usize,
        placement: (V, Option<&motion::Binding>),
    ) -> Result<(usize, usize)> {
        let (pivot, skin) = placement;
        let m = &part.mesh;
        let mut groups = BTreeMap::<u32, Vec<usize>>::new();
        for i in 0..m.triangles().len() {
            groups.entry(slot(m, i)).or_default().push(i);
        }
        let mut count = 0;
        let mut prims = vec![];
        for (s, indices) in groups {
            let key_name = format!("LOD{}_slot_{s}", tex / 3);
            let mat = self
                .materials
                .iter()
                .position(|v| v["name"] == key_name)
                .unwrap_or_else(|| {
                    self.material(
                        s,
                        tex,
                        palette
                            .get(&s)
                            .copied()
                            .unwrap_or_else(|| Surface::swatch(s)),
                    )
                });
            let mut verts = HashMap::new();
            let (mut joints, mut weights) = (Vec::new(), Vec::new());
            let (mut positions, mut normals, mut uv, mut tangents, mut list) =
                (vec![], vec![], vec![], vec![], vec![]);
            for i in indices {
                for (k, &id) in m.triangles()[i].iter().enumerate() {
                    let n = frames[i].n[k].as_vec3();
                    let t = frames[i].t[k].as_vec3();
                    if !n.is_finite() || !t.is_finite() || t.dot(n).abs() > 1e-5 {
                        return Err("invalid tangent frame".into());
                    }
                    let key = (id, coords[i].chart, n.to_array().map(f32::to_bits));
                    let idx = verts.entry(key).or_insert_with(|| {
                        let idx = positions.len() as u32 / 3;
                        positions.extend((m.positions()[id as usize] - pivot).as_vec3().to_array());
                        if let Some(s) = skin {
                            let ([a, b], u) = s.weights(m.positions()[id as usize]);
                            let v = u as f32;
                            joints.extend([
                                if v == 1. { 0 } else { a as u8 },
                                if v == 0. { 0 } else { b as u8 },
                                0,
                                0,
                            ]);
                            weights.extend([1. - v, v, 0., 0.]);
                        }
                        normals.extend(n.to_array());
                        tangents.extend(t.extend(1.).to_array());
                        uv.extend(coords[i].uv[k].as_vec2().to_array());
                        idx
                    });
                    list.push(*idx);
                }
            }
            count += verts.len();
            prims.push(
                json!({"indices":self.index(&list),"material":mat,"attributes":{
                "POSITION":self.attr(&positions,3,true),"NORMAL":self.attr(&normals,3,false),
                "TEXCOORD_0":self.attr(&uv,2,false),"TANGENT":self.attr(&tangents,4,false)}}),
            );
            if skin.is_some() {
                let view = self.view(&joints, Some(34962));
                let accessor = self.accessors.len();
                self.accessors.push(json!({"bufferView":view,"componentType":5121,"type":"VEC4","count":joints.len()/4}));
                let attrs = &mut prims.last_mut().unwrap()["attributes"];
                attrs["JOINTS_0"] = json!(accessor);
                attrs["WEIGHTS_0"] = json!(self.attr(&weights, 4, false));
            }
        }
        let idx = self.meshes.len();
        self.meshes
            .push(json!({"name":part.name,"primitives":prims}));
        Ok((idx, count))
    }

    pub fn proxy(&mut self, part: &Part, pivot: V) -> usize {
        let m = &part.mesh;
        let pts: Vec<_> = m
            .positions()
            .iter()
            .flat_map(|p| (*p - pivot).as_vec3().to_array())
            .collect();
        let tri: Vec<_> = m.triangles().iter().flatten().copied().collect();
        let p = self.attr(&pts, 3, true);
        let i = self.index(&tri);
        let id = self.meshes.len();
        self.meshes.push(
            json!({"name":part.name,"primitives":[{"indices":i,"attributes":{"POSITION":p}}]}),
        );
        id
    }
    pub fn node(&mut self, name: &str, mesh: Option<usize>, delta: V) -> usize {
        let mut node = json!({"name":name});
        if let Some(m) = mesh {
            node["mesh"] = json!(m);
        } else {
            node["extras"] = json!({"socket":true});
        }
        if delta != V::ZERO {
            node["translation"] = json!(delta.as_vec3().to_array());
        }
        self.nodes.push(node);
        self.nodes.len() - 1
    }
    pub fn scene(&mut self, name: String, nodes: Vec<usize>) {
        self.scenes.push(json!({"name":name,"nodes":nodes}));
    }
    fn key_data(&mut self, data: &[f32], width: usize) -> usize {
        let bytes: Vec<_> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes, None);
        let attr = if width == 1 {
            json!({"bufferView":view,"componentType":5126,"count":data.len(),"type":"SCALAR","min":[0.0],"max":[data.last().unwrap()]})
        } else {
            json!({"bufferView":view,"componentType":5126,"count":data.len()/width,"type":format!("VEC{width}")})
        };
        self.accessors.push(attr);
        self.accessors.len() - 1
    }
    pub fn animate(
        &mut self,
        clip: &motion::Timeline<'_>,
        levels: usize,
        pivot: V,
    ) -> Result<Value> {
        let mut channels = Vec::new();
        let mut samplers = Vec::new();
        let mut tracks = Vec::new();
        let mut duration = 0f32;
        for t in clip.joints() {
            let (times, values) = t.channel();
            let width = if t.kind == motion::Kind::Hinge { 4 } else { 3 };
            samplers.push(json!({"input":self.key_data(&times,1),"output":self.key_data(&values,width),"interpolation":"LINEAR"}));
            duration = duration.max(*times.last().unwrap());
            tracks.push(json!({"name":t.name,"keys":times.len(),"members":t.members,"parent":t.parent,"pivot_relative_m":(t.origin-pivot).as_vec3().to_array()}));
        }
        for level in 0..levels {
            let ids = self.scenes[level]["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i.as_u64().unwrap() as usize)
                .collect::<Vec<_>>();
            let mut by_name = BTreeMap::new();
            for &i in &ids {
                by_name.insert(self.nodes[i]["name"].as_str().unwrap().to_owned(), i);
            }
            let mut attached = BTreeSet::new();
            let mut offsets: Vec<usize> = vec![];
            let mut roots = vec![];
            // Apply T(p) R(t) T(-p) to existing node translations, including reused meshes.
            for (index, t) in clip.joints().iter().enumerate() {
                let mut children = vec![];
                for s in &t.members {
                    let &id = by_name
                        .get(s)
                        .ok_or_else(|| format!("LOD{level} lacks animated part {s}"))?;
                    attached.insert(id);
                    children.push(id);
                }
                let slider = t.kind == motion::Kind::Slider;
                let shift = if slider {
                    glam::Vec3::ZERO
                } else {
                    (t.origin - pivot).as_vec3()
                };
                if !shift.is_finite() {
                    return Err("animation pivot exceeds GLB precision".into());
                }
                let path = if slider { "translation" } else { "rotation" };
                let child = self.nodes.len();
                offsets.push(child);
                self.nodes
                    .push(json!({"translation":(-shift).to_array(),"children":children}));
                let joint = self.nodes.len();
                self.nodes
                    .push(json!({"name":t.name,"translation":shift.to_array(),"children":[child]}));
                if let Some(parent) = t.parent {
                    self.nodes[offsets[parent]]["children"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!(joint));
                } else {
                    roots.push(joint);
                }
                channels.push(json!({"sampler":index,"target":{"node":joint,"path":path}}));
            }
            for &node in &offsets {
                if self.nodes[node]["children"]
                    .as_array()
                    .is_some_and(Vec::is_empty)
                {
                    self.nodes[node].as_object_mut().unwrap().remove("children");
                }
            }
            for (name, &id) in &by_name {
                let Some(skin) = clip.skin(name) else {
                    continue;
                };
                let mut matrices = vec![];
                let mut joints = vec![];
                for &i in skin.joints() {
                    let t = &clip.joints()[i];
                    let shift = if t.kind == motion::Kind::Slider {
                        V::ZERO
                    } else {
                        pivot - t.origin
                    };
                    matrices.extend(
                        glam::Mat4::from_translation(shift.as_vec3())
                            .to_cols_array()
                            .into_iter()
                            .flat_map(f32::to_le_bytes),
                    );
                    joints.push(offsets[i] + 1);
                }
                let view = self.view(&matrices, None);
                let accessor = self.accessors.len();
                self.accessors.push(json!({"bufferView":view,"componentType":5126,"type":"MAT4","count":joints.len()}));
                self.nodes[id]["skin"] = json!(self.skins.len());
                self.skins.push(json!({"name":format!("{name}_LOD{level}"),"joints":joints,"inverseBindMatrices":accessor}));
            }
            roots.extend(ids.into_iter().filter(|i| !attached.contains(i)));
            self.scenes[level]["nodes"] = json!(roots);
        }
        self.animation = Some(json!({"name":clip.name,"channels":channels,"samplers":samplers}));
        let mut report = json!({"name":clip.name,"duration_seconds":duration,"tracks":tracks,"validation":"Binding and keyframes only. Clearance checks cover the rest pose. Sockets and collisions remain static."});
        if clip.linkage_count() > 0 {
            report["linkages"] = json!(clip.linkage_count());
            report["closure"] = json!(
                "Baked from native planar solves. GLB interpolation between samples is approximate."
            );
        }
        Ok(report)
    }
    pub fn encode(self, manifest: &Value) -> Result<Vec<u8>> {
        let mut doc = json!({"asset":{"version":"2.0","generator":"Axiom game build"},
         "scene":0,"scenes":self.scenes,"nodes":self.nodes,"meshes":self.meshes,"buffers":[{"byteLength":self.bin.len()}],
         "accessors":self.accessors,"bufferViews":self.views,"samplers":[{"magFilter":9729,"minFilter":9987,"wrapS":33071,"wrapT":33071}],
         "materials":self.materials,"textures":self.textures,"images":self.images,"extras":{"axiom":manifest}});
        if let Some(animation) = self.animation {
            doc["animations"] = json!([animation]);
        }
        if !self.skins.is_empty() {
            doc["skins"] = json!(self.skins);
        }
        if !self.used.is_empty() {
            doc["extensionsUsed"] = json!(self.used);
        }
        let mut head = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
        head.resize(head.len().next_multiple_of(4), b' ');
        let n = head.len() + self.bin.len() + 28;
        if n > 512 * 1024 * 1024 {
            return Err("game GLB exceeds 512 MiB".into());
        }
        let mut data = Vec::with_capacity(n);
        data.extend(b"glTF");
        data.extend(2u32.to_le_bytes());
        data.extend((n as u32).to_le_bytes());
        for (tag, bytes) in [(b"JSON", head), (b"BIN\0", self.bin)] {
            data.extend((bytes.len() as u32).to_le_bytes());
            data.extend(tag);
            data.extend(bytes);
        }
        Ok(data)
    }
}
