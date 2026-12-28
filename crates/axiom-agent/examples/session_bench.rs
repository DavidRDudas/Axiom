//! Test a real stdio child process. Each timing includes the request and complete response.
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    time::Instant,
};

fn main() {
    let program = std::env::args_os()
        .nth(1)
        .expect("supply path to axiom executable");
    let mut child = Command::new(program)
        .arg("serve")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut samples = vec![];
    let source = include_str!("../../../examples/table.ax");
    let mut exchange = |label: &str, method: &str, p: Value| {
        let i = samples.len();
        let request = json!({"jsonrpc":"2.0","id":i,"method":method,"params":p}).to_string();
        let start = Instant::now();
        writeln!(input, "{request}").unwrap();
        input.flush().unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let ms = start.elapsed().as_secs_f64() * 1000.;
        let r: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(r["id"], i);
        assert!(r["error"].is_null(), "{r}");
        let result = &r["result"];
        samples.push(json!({"request":label,"request_bytes":request.len(),"response_bytes":line.trim_end().len(),"roundtrip_ms":ms,"tool_error":result["isError"],"revision":result["structuredContent"]["revision"]}));
        if method == "initialize" {
            writeln!(
                input,
                "{}",
                json!({"jsonrpc":"2.0","method":"notifications/initialized"})
            )
            .unwrap();
        }
        result.clone()
    };
    let init = exchange(
        "initialize",
        "initialize",
        json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"session-bench","version":"1"}}),
    );
    assert_eq!(init["protocolVersion"], "2025-11-25");
    let catalog = exchange("tools/list", "tools/list", json!({}));
    assert_eq!(catalog["tools"].as_array().unwrap().len(), 16);
    let mut call = |label: &str, name: &str, mut a: Value| {
        a["session"] = json!("desk");
        let result = exchange(label, "tools/call", json!({"name":name,"arguments":a}));
        assert_eq!(result["isError"], label == "invalid edit", "{result}");
        result["structuredContent"].clone()
    };
    call("create", "create_scene", json!({"source":source}));
    call(
        "invalid edit",
        "apply_transaction",
        json!({"revision":0,"changes":{"width":"-1m"}}),
    );
    let s = call("after rejection", "inspect_scene", json!({}));
    assert_eq!(s["revision"], 0);
    call(
        "set width to 2m",
        "apply_transaction",
        json!({"revision":0,"changes":{"width":"2m"}}),
    );
    let diff = call("compare", "compare_revisions", json!({}));
    assert_eq!(diff["result"]["parameters"]["width"]["after"], 2.);
    call("solve", "solve", json!({}));
    call("validate", "validate", json!({}));
    call(
        "top",
        "query_object",
        json!({"object":"top","anchor":"center"}),
    );
    call(
        "four views",
        "render_preview",
        json!({"quad":true,"width":320,"height":200,"samples":4,"seed":27}),
    );
    call("export", "export_asset", json!({"format":"glb"}));
    call("undo", "history", json!({"revision":1,"action":"undo"}));
    call("close", "close_scene", json!({"revision":2}));
    drop(input);
    assert!(child.wait().unwrap().success());
    println!(
        "{}",
        serde_json::to_string_pretty(
            &json!({"scene":"examples/table.ax","source_bytes":source.len(),"calls":samples})
        )
        .unwrap()
    )
}
