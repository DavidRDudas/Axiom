use super::*;
use axiom_geometry::{Bvh, DEFAULT_SCAN_BUDGET, Mesh, Point, RepairPolicy};
use base64::{Engine, engine::general_purpose::STANDARD};

type Result<T> = std::result::Result<T, Value>;
fn changes(a: &Value) -> Vec<(&str, &str)> {
    a["changes"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.as_str(), v.as_str().unwrap()))
        .collect()
}
fn stats(e: &Evaluation) -> Value {
    let t = &e.scene.solve;
    let r = &e.scene.rotation;
    json!({"translation_error_m":t.max_hard_error_m,"angle_error_rad":r.max_error_rad,
    "free_translation":t.degrees_of_freedom,"free_rotation":r.degrees_of_freedom,"clearances":e.scene.clearances.len(),
    "translation_converged":t.converged,"rotation_converged":r.converged})
}
const PAGE: usize = 32;
fn page<T>(items: &[T], offset: usize) -> &[T] {
    let rest = items.get(offset..).unwrap_or_default();
    &rest[..rest.len().min(PAGE)]
}
fn next_page(total: usize, offset: usize) -> Option<usize> {
    let next = offset.saturating_add(PAGE);
    (next < total).then_some(next)
}
// Preserve the failures that explain a rejected edit without echoing all satisfied rows.
fn diagnostic(mut error: axiom_language::Diagnostic) -> Value {
    let mut totals = json!({});
    if let Some(solve) = &mut error.solve {
        totals["translation"] = json!(solve.residuals.len());
        totals["conflicts"] = json!(solve.conflicts.len());
        if solve.residuals.iter().any(|r| r.violation) {
            solve.residuals.retain(|r| r.violation);
        }
        solve.residuals.truncate(PAGE);
        solve.conflicts.truncate(PAGE);
    }
    if let Some(rotation) = &mut error.rotation {
        totals["rotation"] = json!(rotation.residuals_rad.len());
        rotation
            .residuals_rad
            .sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        rotation.residuals_rad.truncate(PAGE);
    }
    let mut data = json!(error);
    if error.solve.is_some() || error.rotation.is_some() {
        data["original_counts"] = totals;
    }
    data
}
fn summary(e: &Evaluation, offset: usize) -> Value {
    let params = e.bindings.iter().filter(|(_, b)| b.parameter);
    let page = params
        .clone()
        .skip(offset)
        .take(PAGE)
        .map(|(k, b)| (k, json!({"value":b.value,"unit":b.unit})))
        .collect::<BTreeMap<_, _>>();
    let mut result = json!({"parts":e.parts.len(),"objects":e.parts.iter().skip(offset).take(PAGE).map(|p|&p.name).collect::<Vec<_>>(),
    "parameter_count":params.clone().count(),"parameters":page,"offset":offset,"next_offset":next_page(params.count().max(e.parts.len()),offset),
    "triangles":e.parts.iter().map(|p|p.mesh.triangles().len()).sum::<usize>(),"solver":stats(e)});
    if !e.conversions.is_empty() {
        result["conversions"] = json!(e.conversions);
    }
    result
}
fn compare(old: &Evaluation, new: &Evaluation, offset: usize) -> Value {
    let mut changed = vec![];
    let mut changed_count = 0usize;
    for (a, b) in old.parts.iter().zip(&new.parts) {
        if a.mesh.positions() != b.mesh.positions()
            || a.mesh.triangles() != b.mesh.triangles()
            || a.mesh.labels() != b.mesh.labels()
        {
            changed_count += 1;
            if changed_count <= offset || changed.len() == PAGE {
                continue;
            }
            changed.push(json!({"object":b.name,"before_m":a.mesh.bounds(),"after_m":b.mesh.bounds(),"triangle_delta":b.mesh.triangles().len() as i64-a.mesh.triangles().len() as i64}));
        }
    }
    let changed_params = new
        .bindings
        .iter()
        .filter(|(k, b)| b.parameter && b.value != old.bindings[*k].value);
    let param_count = changed_params.clone().count();
    let params = changed_params
        .skip(offset)
        .take(PAGE)
        .map(|(k, b)| {
            (
                k,
                json!({"before":old.bindings[k].value,"after":b.value,"unit":b.unit}),
            )
        })
        .collect::<BTreeMap<_, _>>();
    json!({"changed_object_count":changed_count,"objects":changed,"parameters":params,
        "changed_parameter_count":param_count,"offset":offset,"next_offset":next_page(param_count.max(changed_count),offset),
        "finishes_changed":json!(old.finishes)!=json!(new.finishes)})
}
fn repair(a: &Value) -> Result<Value> {
    let positions: Vec<Point> =
        serde_json::from_value(a["positions"].clone()).map_err(|e| json!(e.to_string()))?;
    let triangles =
        serde_json::from_value(a["triangles"].clone()).map_err(|e| json!(e.to_string()))?;
    let mesh = Mesh::new(positions, triangles)?;
    let plan = mesh.plan_repair(RepairPolicy {
        max_removed_duplicates: 1024,
        max_flipped_faces: 4096,
    })?;
    Ok(tool_reply(json!({"proposal":plan,"applied":false}), false))
}
fn attach(meta: Value, content: Value) -> Value {
    let mut r = tool_reply(meta, false);
    r["content"].as_array_mut().unwrap().push(content);
    r
}
fn image(a: &Value, e: &Evaluation, revision: u64, cancel: &AtomicBool) -> Result<Value> {
    let gpu = a["gpu"].as_bool().unwrap_or(false);
    let number = |k: &str, d: u64| a[k].as_u64().unwrap_or(d);
    let int = |k: &str, d: u64| u32::try_from(number(k, d)).map_err(|_| json!("out of range"));
    let opts = axiom_render::Settings {
        width: int("width", 384)? as usize,
        height: int("height", 256)? as usize,
        samples: int("samples", if gpu { 1 } else { 4 })?,
        quad: a["quad"].as_bool().unwrap_or(false),
        seed: number("seed", 0),
        bounces: int("bounces", if gpu { 10 } else { 8 })?,
        pass: a["pass"].as_str().unwrap_or("beauty").parse()?,
        azimuth: a["azimuth"].as_f64().unwrap_or(24.),
        elevation: a["elevation"].as_f64().unwrap_or(17.),
        denoise: a["denoise"].as_bool().unwrap_or(false),
        floor: a["floor"].as_bool().unwrap_or(true),
        exposure: a["exposure"].as_f64().unwrap_or(0.),
        fov: a["fov"].as_f64().unwrap_or(30.),
        studio: a["studio"].as_f64().unwrap_or(1.),
        aperture: a["aperture"].as_f64().unwrap_or(0.),
        adaptive: a["adaptive"].as_f64().unwrap_or(0.),
        min_samples: int("min_samples", 16)?,
    };
    if opts.width > 1024
        || opts.height > 1024
        || opts.samples > 64
        || gpu
            && [
                "seed",
                "bounces",
                "adaptive",
                "min_samples",
                "denoise",
                "aperture",
            ]
            .iter()
            .any(|k| a.get(k).is_some())
    {
        return Err(json!(
            "preview maximum 1024 px and 64 samples. Seed, bounces, aperture, denoise and adaptive controls are CPU only"
        ));
    }
    let mut meta = json!({"revision":revision,"settings":opts,"gpu":gpu});
    let png = if gpu {
        axiom_gpu::preview(&e.parts, &e.finishes, &opts)?.0
    } else {
        let mut job = axiom_render::Progressive::new(&e.parts, &e.finishes, &opts)?;
        meta["sampling"] = json!(job.advance_cancellable(opts.samples, cancel)?);
        job.frame()?.png()?
    };
    if opts.pass == axiom_render::Pass::Object {
        meta["object_ids"] = json!(
            e.parts
                .iter()
                .enumerate()
                .map(|(i, p)| (i + 1, &p.name))
                .collect::<BTreeMap<_, _>>()
        );
    }
    Ok(attach(
        meta,
        json!({"type":"image","mimeType":"image/png","data":STANDARD.encode(png)}),
    ))
}
fn export(a: &Value, e: &Evaluation, rev: u64) -> Result<Value> {
    let (file, kind, asset) = if a["format"] == "glb" {
        e.scene.check_f32_clearance(&e.parts)?;
        (
            "asset.glb",
            "model/gltf-binary",
            axiom_export::glb_with_finishes(&e.parts, &e.finishes)?,
        )
    } else {
        ("asset.obj", "model/obj", axiom_export::obj(&e.parts)?)
    };
    if asset.bytes.len() > 8 * 1024 * 1024 {
        return Err(json!("inline asset exceeds 8 MiB, use CLI export"));
    }
    Ok(attach(
        json!({"revision":rev,"bytes":asset.bytes.len(),"max_position_error_m":asset.max_position_error_m}),
        json!({"type":"resource","resource":{"uri":format!("axiom://revision/{rev}/{file}"),"mimeType":kind,"blob":STANDARD.encode(asset.bytes)}}),
    ))
}

impl Server {
    pub(super) fn call(&mut self, name: &str, a: &Value, cancel: &AtomicBool) -> Result<Value> {
        if name == "spec" {
            let text = match a["topic"].as_str() {
                Some("constraints") => axiom_language::CONSTRAINTS,
                Some("render") => {
                    "render_preview accepts beauty, normals, albedo, depth, ao, position, silhouette, roughness, object, material. quad adds front, right and top views. CPU supports seed, bounces, aperture, adaptive, min_samples, denoise and 1..64 samples. GPU uses 1 or 4 samples. Set exposure, studio, floor, azimuth, elevation and fov on either backend. Angles are degrees."
                }
                _ => axiom_language::SPEC,
            };
            return Ok(tool_reply(json!({"spec":text}), false));
        }
        if name == "repair_proposal" {
            return repair(a);
        }
        let key = a["session"].as_str().ok_or("missing session")?;
        if name == "create_scene" {
            if self.models.contains_key(key) {
                return Err(json!("session already exists"));
            }
            if self.models.len() >= 4 {
                return Err(json!("close one of the four active sessions first"));
            }
            let session = Session::with_settings(a["source"].as_str().unwrap(), &changes(a))
                .map_err(diagnostic)?;
            self.models.insert(key.into(), session);
        }
        let session = self.models.get_mut(key).ok_or("unknown session")?;
        let rev = session.revision();
        if let Some(expected) = a["revision"].as_u64()
            && expected != rev
        {
            return Err(json!({"code":"STALE_REVISION","current":rev}));
        }
        if name == "close_scene" {
            self.models.remove(key);
            return Ok(tool_reply(json!({"closed":key}), false));
        }
        let offset = usize::try_from(a["offset"].as_u64().unwrap_or(0))
            .map_err(|_| json!("invalid offset"))?;
        if name == "checkpoint" {
            let label = a["name"].as_str().unwrap();
            match a["action"].as_str() {
                Some("save") => session.save_checkpoint(label).map_err(diagnostic)?,
                Some("remove") => {
                    if !session.remove_checkpoint(label) {
                        return Err(json!({"code":"UNKNOWN_CHECKPOINT","name":label}));
                    }
                }
                Some("restore") => {
                    session.restore_checkpoint(label).map_err(diagnostic)?;
                }
                _ => return Err(json!("invalid checkpoint action")),
            }
        }
        if matches!(name, "apply_transaction" | "history") {
            if name == "apply_transaction" {
                let settings = changes(a);
                if settings.is_empty() {
                    return Err(json!("empty edit"));
                }
                session.edit(&settings).map_err(diagnostic)?;
            } else {
                let ok = if a["action"] == "undo" {
                    session.undo()
                } else {
                    session.redo()
                };
                if !ok {
                    return Err(json!("no history in this direction"));
                }
            }
        }
        let e = session.current();
        let current = session.revision();
        let part = |k: &str| {
            e.parts
                .iter()
                .find(|p| Some(p.name.as_str()) == a[k].as_str())
                .ok_or("unknown object")
        };
        let data = match name {
            "inspect_scene" | "create_scene" | "apply_transaction" | "history" => {
                summary(e, offset)
            }
            "list_checkpoints" | "checkpoint" => {
                json!({"checkpoints":session.checkpoints().collect::<BTreeMap<_,_>>()})
            }
            "solve" if a["details"] == true => {
                let mut t = e.scene.solve.clone();
                let mut r = e.scene.rotation.clone();
                let c = &e.scene.clearances;
                let counts = [t.residuals.len(), r.residuals_rad.len(), c.len()];
                t.residuals = page(&t.residuals, offset).to_vec();
                r.residuals_rad = page(&r.residuals_rad, offset).to_vec();
                json!({"translation":t,"rotation":r,"clearances":page(c,offset),"offset":offset,"next_offset":next_page(*counts.iter().max().unwrap(),offset),
                    "counts":{"translation":counts[0],"rotation":counts[1],"clearances":counts[2]}})
            }
            "solve" => stats(e),
            "validate" => {
                let clear = e.scene.check_f32_clearance(&e.parts)?;
                json!({"solid_checks":"passed at publication","checked_parts":e.parts.len(),"wall_thickness":"unchecked",
            "solver":stats(e),"rounded_clearances":page(&clear,offset),"offset":offset,"next_offset":next_page(clear.len(),offset)})
            }
            "compare_revisions" => {
                let lookup = |k: &str| -> Result<_> {
                    if let Some(label) = a[k].as_str() {
                        session
                            .checkpoint(label)
                            .ok_or_else(|| json!({"code":"UNKNOWN_CHECKPOINT","name":label}))
                    } else if k == "from" && a.get("to").is_none() {
                        let prior = session.previous().ok_or("no previous revision")?;
                        Ok((current - 1, prior))
                    } else {
                        Ok((current, e))
                    }
                };
                let (from, old) = lookup("from")?;
                let (to, new) = lookup("to")?;
                let mut diff = compare(old, new, offset);
                diff["from"] = json!(from);
                diff["to"] = json!(to);
                diff
            }
            "query_object" => {
                let p = part("object")?;
                let entity = e.scene.entities.get(&p.name).ok_or("missing entity")?;
                let anchor = a["anchor"]
                    .as_str()
                    .map(|k| entity.world_anchor(k))
                    .transpose()?;
                json!({"entity":entity,"anchor_m":anchor,"mesh":p.mesh.inspect(),"binding":e.bindings.get(&p.name)})
            }
            "proximity" => {
                if a["a"] == a["b"] {
                    return Err(json!("select two distinct objects"));
                }
                let x = Bvh::new(&part("a")?.mesh);
                let y = Bvh::new(&part("b")?.mesh);
                json!(x.proximity(&y, DEFAULT_SCAN_BUDGET)?)
            }
            "render_preview" => return image(a, e, current, cancel),
            "export_asset" => return export(a, e, current),
            _ => return Err(json!("unknown tool")),
        };
        Ok(tool_reply(
            json!({"session":key,"revision":current,"result":data}),
            false,
        ))
    }
}
