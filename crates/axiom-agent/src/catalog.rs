use super::*;

pub fn tools() -> Vec<Value> {
    let mut entries = vec![];
    let mut add = |name: &str, description: &str, required: &[&str], properties: Value| {
        entries.push(json!({"name":name,"description":description,"inputSchema":{
            "type":"object","properties":properties,"required":required,"additionalProperties":false
        }}))
    };
    let s = json!({"type":"string","minLength":1});
    let id = json!({"type":"string","minLength":1,"maxLength":64,"description":"Session name chosen by the caller"});
    let checkpoint = json!({"type":"string","minLength":1,"maxLength":64,"description":"Case-sensitive checkpoint name within this session"});
    let n = json!({"type":"integer","minimum":0});
    let number = json!({"type":"number"});
    let b = json!({"type":"boolean"});
    let revision = json!({"type":"integer","minimum":0,"description":"Last observed revision. Stale mutations fail."});
    let settings = json!({"type":"object","additionalProperties":s,"description":"Parameter name to literal with units, for example width to 2m"});
    let triple = |kind: &str| json!({"type":"array","items":{"type":"array","items":{"type":kind},"minItems":3,"maxItems":3},"maxItems":65536});
    add(
        "spec",
        "Read a focused Axiom language reference.",
        &[],
        json!({"topic":{"type":"string","enum":["geometry","constraints","render"]}}),
    );
    add(
        "create_scene",
        "Parse, solve and validate source. Keep the session in memory at revision 0.",
        &["session", "source"],
        json!({"session":id,"source":s,"changes":settings}),
    );
    add(
        "inspect_scene",
        "List up to 32 part names and parameters per page plus solver errors.",
        &["session"],
        json!({"session":id,"offset":n}),
    );
    add(
        "query_object",
        "Inspect one solved part, topology, world transform and optional anchor.",
        &["session", "object"],
        json!({"session":id,"object":s,"anchor":s}),
    );
    add(
        "proximity",
        "Measure closest points, containment and solid distance for two parts.",
        &["session", "a", "b"],
        json!({"session":id,"a":s,"b":s}),
    );
    add(
        "apply_transaction",
        "Set one or more parameters atomically. Failures retain the prior model.",
        &["session", "revision", "changes"],
        json!({"session":id,"revision":revision,"changes":settings}),
    );
    add(
        "history",
        "Undo or redo one transaction. Each success advances the revision.",
        &["session", "revision", "action"],
        json!({"session":id,"revision":revision,"action":{"type":"string","enum":["undo","redo"]}}),
    );
    add(
        "checkpoint",
        "Save or remove a named snapshot without changing the revision. Restore publishes an undoable revision. Up to eight names.",
        &["session", "revision", "action", "name"],
        json!({"session":id,"revision":revision,"action":{"type":"string","enum":["save","restore","remove"]},"name":checkpoint}),
    );
    add(
        "list_checkpoints",
        "List saved checkpoint names and original revision numbers.",
        &["session"],
        json!({"session":id}),
    );
    add(
        "compare_revisions",
        "Compare from and to checkpoint names. Defaults to previous vs current. Use offset to advance pages of 32.",
        &["session"],
        json!({"session":id,"from":checkpoint,"to":checkpoint,"offset":n}),
    );
    add(
        "solve",
        "Report the cached solution and optionally pages of 32 residuals and clearances per category.",
        &["session"],
        json!({"session":id,"details":b,"offset":n}),
    );
    add(
        "validate",
        "Report checks performed at publication and verify all f32 clearances for export. Pages of 32.",
        &["session"],
        json!({"session":id,"offset":n}),
    );
    add(
        "render_preview",
        "Return a PNG as MCP image content. CPU defaults to 4 samples. GPU uses 1 or 4. quad returns a four-view sheet.",
        &["session"],
        json!({"session":id,"gpu":b,"width":n,"height":n,"samples":n,"quad":b,"pass":s,"azimuth":number,"elevation":number,"seed":n,"bounces":n,"denoise":b,"floor":b,"exposure":number,"studio":number,"fov":number,"aperture":number,"adaptive":number,"min_samples":n}),
    );
    add(
        "repair_proposal",
        "Dry run on indexed input triangles in metres. Return duplicate removals and winding flips. No session edits.",
        &["positions", "triangles"],
        json!({"positions":triple("number"),"triangles":triple("integer")}),
    );
    add(
        "export_asset",
        "Return validated GLB or OBJ bytes inline as a base64 embedded resource, up to 8 MiB.",
        &["session", "format"],
        json!({"session":id,"format":{"type":"string","enum":["glb","obj"]}}),
    );
    add(
        "close_scene",
        "Release model and history.",
        &["session", "revision"],
        json!({"session":id,"revision":revision}),
    );
    entries
}

// Validate the subset of JSON Schema used above. Array element conversion is performed by serde.
pub fn check(schema: &Value, args: &Value) -> Result<(), String> {
    let fields = args.as_object().ok_or("arguments must be an object")?;
    for k in schema["required"].as_array().unwrap() {
        if !fields.contains_key(k.as_str().unwrap()) {
            return Err(format!("missing {k}"));
        }
    }
    for (k, v) in fields {
        let spec = &schema["properties"][k];
        let ok = match spec["type"].as_str() {
            Some("string") => v.as_str().is_some_and(|s| {
                !s.is_empty()
                    && s.chars().count() as u64 <= spec["maxLength"].as_u64().unwrap_or(u64::MAX)
            }),
            Some("integer") => v.is_u64(),
            Some("number") => v.is_number(),
            Some("object") => v.as_object().is_some_and(|m| {
                m.values()
                    .all(|x| x.as_str().is_some_and(|s| !s.is_empty()))
            }),
            Some("boolean") => v.is_boolean(),
            Some("array") => v.as_array().is_some_and(|a| a.len() <= 65536),
            _ => false,
        };
        if !ok
            || spec["enum"]
                .as_array()
                .is_some_and(|choices| !choices.contains(v))
        {
            return Err(format!("invalid argument {k}"));
        }
    }
    Ok(())
}
