use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
fn run(requests: Vec<(&str, Value)>) -> Vec<Value> {
    let mut stream = String::from(
        "{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-11-25\"}}\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
    );
    for (i, (name, a)) in requests.iter().enumerate() {
        stream += &format!(
            "{}\n",
            json!({"jsonrpc":"2.0","id":i+1,"method":"tools/call","params":{"name":name,"arguments":a}})
        );
    }
    let mut bytes = vec![];
    axiom_agent::serve(stream.as_bytes(), &mut bytes).unwrap();
    let replies = String::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(replies.len(), requests.len() + 1);
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-11-25");
    replies
        .into_iter()
        .enumerate()
        .skip(1)
        .map(|(i, r)| {
            assert_eq!(r["id"], i);
            r["result"].clone()
        })
        .collect()
}
fn model() -> Value {
    json!({"session":"test","source":"param size = 10mm\na = box(size)\nb = box(1mm) | translate(20mm,0,0)\nemit(a,b)"})
}
#[test]
fn stale_revision_rollback_and_history() {
    let req = json!({"session":"test"});
    let r = run(vec![
        ("create_scene", model()),
        (
            "apply_transaction",
            json!({"session":"test","revision":0,"changes":{"size":"-1mm"}}),
        ),
        ("inspect_scene", req.clone()),
        (
            "apply_transaction",
            json!({"session":"test","revision":0,"changes":{"size":"14mm"}}),
        ),
        ("compare_revisions", req.clone()),
        (
            "apply_transaction",
            json!({"session":"test","revision":0,"changes":{"size":"20mm"}}),
        ),
        (
            "history",
            json!({"session":"test","revision":1,"action":"undo"}),
        ),
        (
            "history",
            json!({"session":"test","revision":2,"action":"redo"}),
        ),
        ("proximity", json!({"session":"test","a":"a","b":"b"})),
        (
            "query_object",
            json!({"session":"test","object":"a","anchor":"top"}),
        ),
        ("close_scene", json!({"session":"test","revision":3})),
        ("inspect_scene", req),
    ]);
    assert_eq!(r[0]["isError"], false);
    assert_eq!(r[1]["isError"], true);
    assert_eq!(r[2]["structuredContent"]["revision"], 0);
    assert_eq!(r[3]["structuredContent"]["revision"], 1);
    assert_eq!(
        r[4]["structuredContent"]["result"]["changed_object_count"],
        1
    );
    assert_eq!(
        r[5]["structuredContent"]["diagnostic"]["code"],
        "STALE_REVISION"
    );
    assert_eq!(
        r[6]["structuredContent"]["result"]["parameters"]["size"]["value"],
        0.01
    );
    assert_eq!(r[7]["structuredContent"]["revision"], 3);
    let gap = r[8]["structuredContent"]["result"]["solid_distance_m"]
        .as_f64()
        .unwrap();
    assert!((gap - 0.0125).abs() < 1e-12);
    assert_eq!(r[9]["structuredContent"]["result"]["mesh"]["triangles"], 12);
    assert_eq!(r[10]["isError"], false);
    assert_eq!(r[11]["isError"], true);
}
#[test]
fn image_resource_and_proposal() {
    let mesh = axiom_geometry::cuboid(axiom_geometry::Point::ONE).unwrap();
    let mut indices = mesh.triangles().to_vec();
    indices[0].swap(1, 2);
    indices.push(indices[2]);
    let r = run(vec![
        ("create_scene", model()),
        (
            "render_preview",
            json!({"session":"test","width":36,"height":24,"quad":true}),
        ),
        ("export_asset", json!({"session":"test","format":"glb"})),
        (
            "repair_proposal",
            json!({"positions":mesh.positions(),"triangles":indices}),
        ),
    ]);
    assert!(
        STANDARD
            .decode(r[1]["content"][1]["data"].as_str().unwrap())
            .unwrap()
            .starts_with(b"\x89PNG")
    );
    assert!(
        STANDARD
            .decode(r[2]["content"][1]["resource"]["blob"].as_str().unwrap())
            .unwrap()
            .starts_with(b"glTF")
    );
    assert_eq!(
        r[3]["structuredContent"]["proposal"]["removed_faces"],
        json!([12])
    );
    assert_eq!(
        r[3]["structuredContent"]["proposal"]["flipped_faces"],
        json!([0])
    );
}
#[test]
fn malformed_requests_do_not_break_framing() {
    let mut input = vec![b'x'; 4 * 1024 * 1024 + 8];
    input.extend_from_slice(b"\n{\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n");
    let mut out = vec![];
    axiom_agent::serve(input.as_slice(), &mut out).unwrap();
    let s = String::from_utf8(out).unwrap();
    assert_eq!(s.lines().count(), 3);
    assert!(s.contains("-32700") && s.contains("-32600") && s.contains("\"result\":{}"));
}
#[test]
fn checkpoint_comparison_rollback_and_restore_are_session_local() {
    let pin = |name: &str, action: &str, r: u64| json!({"session":"test","name":name,"action":action,"revision":r});
    let edit = |r: u64, x: &str| json!({"session":"test","revision":r,"changes":{"size":x}});
    let args = json!({"session":"test"});
    let r = run(vec![
        ("create_scene", model()),
        ("checkpoint", pin("a", "save", 0)),
        ("apply_transaction", edit(0, "12mm")),
        ("apply_transaction", edit(1, "14mm")),
        ("checkpoint", pin("b", "save", 2)),
        ("apply_transaction", edit(2, "-12mm")),
        (
            "compare_revisions",
            json!({"session":"test","from":"a","to":"b"}),
        ),
        ("checkpoint", pin("a", "restore", 1)),
        ("checkpoint", pin("a", "restore", 2)),
        ("compare_revisions", json!({"session":"test","from":"a"})),
        ("compare_revisions", args.clone()),
        (
            "history",
            json!({"session":"test","revision":3,"action":"undo"}),
        ),
        ("checkpoint", pin("a", "remove", 4)),
        ("list_checkpoints", args.clone()),
        (
            "create_scene",
            json!({"session":"other","source":"a=box(1)"}),
        ),
        ("compare_revisions", json!({"session":"other","from":"b"})),
    ]);
    assert_eq!(r[5]["isError"], true);
    let cmp = &r[6]["structuredContent"]["result"];
    assert_eq!(cmp["from"], 0);
    assert_eq!(cmp["to"], 2);
    assert_eq!(cmp["parameters"]["size"]["after"], 0.014);
    assert_eq!(
        r[7]["structuredContent"]["diagnostic"]["code"],
        "STALE_REVISION"
    );
    assert_eq!(r[8]["structuredContent"]["revision"], 3);
    assert_eq!(
        r[9]["structuredContent"]["result"]["changed_object_count"],
        0
    );
    assert_eq!(r[10]["structuredContent"]["result"]["from"], 2);
    assert_eq!(
        r[11]["structuredContent"]["result"]["parameters"]["size"]["value"],
        0.014
    );
    assert_eq!(
        r[13]["structuredContent"]["result"]["checkpoints"],
        json!({"b":2})
    );
    assert_eq!(
        r[15]["structuredContent"]["diagnostic"]["code"],
        "UNKNOWN_CHECKPOINT"
    );
}
#[test]
fn paged_comparison_and_residuals() {
    let mut source = String::from("param w=10mm\n");
    for i in 0..39 {
        source += &format!("p{i}=box(w)\npin(p{i},{}m,0,0)\n", i + 1);
    }
    let ask = |k| json!({"session":"test","offset":k});
    let details = |k| json!({"session":"test","details":true,"offset":k});
    let r = run(vec![
        ("create_scene", json!({"session":"test","source":source})),
        (
            "apply_transaction",
            json!({"session":"test","revision":0,"changes":{"w":"12mm"}}),
        ),
        ("compare_revisions", ask(0)),
        ("compare_revisions", ask(32)),
        ("solve", details(0)),
        ("solve", details(32)),
        ("solve", details(1000)),
    ]);
    let result = |i: usize| &r[i]["structuredContent"]["result"];
    assert_eq!(result(0)["next_offset"], 32);
    assert_eq!(result(2)["objects"].as_array().unwrap().len(), 32);
    assert_eq!(result(3)["objects"].as_array().unwrap().len(), 7);
    assert_eq!(result(3)["next_offset"], Value::Null);
    assert_eq!(result(4)["next_offset"], 32);
    assert_ne!(
        result(4)["translation"]["residuals"][0]["id"],
        result(5)["translation"]["residuals"][0]["id"]
    );
    assert_eq!(result(6)["translation"]["residuals"], json!([]));
}
#[test]
fn cancelled_preview_has_no_reply_and_ping_still_works() {
    let messages = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"create_scene","arguments":model()}}),
        json!({"jsonrpc":"2.0","id":"large","method":"tools/call","params":{"name":"render_preview","arguments":{"session":"test","width":640,"height":480,"samples":64}}}),
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"large"}}),
        json!({"jsonrpc":"2.0","id":4,"method":"ping"}),
    ];
    let stream = messages
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let mut output = vec![];
    axiom_agent::serve(stream.as_bytes(), &mut output).unwrap();
    let ids = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["id"].clone())
        .collect::<Vec<_>>();
    assert_eq!(ids, json!([1, 2, 4]).as_array().unwrap().clone());
}
#[test]
fn preview_controls_report_sampling_and_reject_invalid_combinations() {
    let r = run(vec![
        ("create_scene", model()),
        (
            "render_preview",
            json!({"session":"test","denoise":true,"width":32,"height":20,"exposure":-0.5,"samples":32,"min_samples":4,"adaptive":0.2,"floor":false}),
        ),
        (
            "render_preview",
            json!({"session":"test","denoise":true,"pass":"depth"}),
        ),
        (
            "render_preview",
            json!({"session":"test","gpu":true,"adaptive":0.1}),
        ),
    ]);
    let response = &r[1]["structuredContent"];
    assert_eq!(response["sampling"]["budget"], 32 * 20 * 32);
    assert_eq!(response["sampling"]["active"], 0);
    assert!(response["sampling"]["paths"].as_u64().unwrap() < 32 * 20 * 32);
    assert_eq!(response["settings"]["exposure"], -0.5);
    assert_eq!(r[2]["isError"], true);
    assert_eq!(r[3]["isError"], true);
}
#[test]
fn conflict_keeps_only_violated_translation_rows() {
    let r = run(vec![
        (
            "create_scene",
            json!({"session":"desk","source":include_str!("../../../examples/table.ax")}),
        ),
        (
            "apply_transaction",
            json!({"session":"desk","revision":0,"changes":{"width":"200mm"}}),
        ),
    ]);
    let d = &r[1]["structuredContent"]["diagnostic"];
    assert_eq!(d["code"], "CONFLICT");
    assert_eq!(d["solve"]["residuals"].as_array().unwrap().len(), 1);
    assert!(d["original_counts"]["translation"].as_u64().unwrap() > 1);
    assert_eq!(d["solve"]["residuals"][0]["violation"], true);
}
