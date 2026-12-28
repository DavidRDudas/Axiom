//! Ordered JSON-RPC over stdio. Scene storage is private to this connection.
use axiom_language::{Evaluation, Session};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, BufRead, Read, Write},
};
mod actions;
mod transport;
use std::sync::atomic::AtomicBool;
pub use transport::serve;
mod catalog;

const MAX_LINE: u64 = 4 * 1024 * 1024;
const LATEST: &str = "2025-11-25";
#[derive(Default)]
struct Server {
    models: BTreeMap<String, Session>,
    started: bool,
    ready: bool,
}
fn failure(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
fn tool_reply(data: Value, error: bool) -> Value {
    json!({"content":[{"type":"text","text":data.to_string()}],"structuredContent":data,"isError":error})
}
impl Server {
    fn dispatch(&mut self, r: Value, cancel: &AtomicBool) -> Option<Value> {
        let id = &r["id"];
        let method = r["method"].as_str().unwrap_or("");
        if r["jsonrpc"] != "2.0"
            || method.is_empty()
            || r.get("id").is_some() && !id.is_string() && !id.is_i64() && !id.is_u64()
        {
            return Some(failure(&Value::Null, -32600, "Invalid Request"));
        }
        if r.get("id").is_none() {
            if self.started && method == "notifications/initialized" {
                self.ready = true
            }
            return None;
        }
        let p = &r["params"];
        let result = match method {
            "ping" => json!({}),
            "initialize" if !self.started => {
                let Some(requested) = p["protocolVersion"].as_str() else {
                    return Some(failure(id, -32602, "protocolVersion required"));
                };
                self.started = true;
                let protocol = match requested {
                    "2024-11-05" | "2025-03-26" | "2025-06-18" | LATEST => requested,
                    _ => LATEST,
                };
                json!({"protocolVersion":protocol,"serverInfo":{"name":"axiom","version":env!("CARGO_PKG_VERSION")},
                "capabilities":{"tools":{"listChanged":false}},
                "instructions":"Use spec then create_scene. Supply revision on edits. Sessions live until close_scene or disconnect. Distances are metres and angles in reports are radians."})
            }
            "initialize" => return Some(failure(id, -32600, "Already initialized")),
            _ if !self.ready => {
                return Some(failure(
                    id,
                    -32002,
                    "Initialize and send notifications/initialized first",
                ));
            }
            "tools/list" => json!({"tools":catalog::tools()}),
            "tools/call" => {
                let Some(tool) = catalog::tools()
                    .into_iter()
                    .find(|t| t["name"] == p["name"])
                else {
                    return Some(failure(id, -32602, "Unknown tool"));
                };
                let empty = json!({});
                let a = p.get("arguments").unwrap_or(&empty);
                let name = tool["name"].as_str().unwrap();
                if let Err(e) = catalog::check(&tool["inputSchema"], a) {
                    return Some(failure(id, -32602, &e));
                }
                match self.call(name, a, cancel) {
                    Ok(reply) => reply,
                    Err(diagnostic) => tool_reply(json!({"diagnostic":diagnostic}), true),
                }
            }
            _ => return Some(failure(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}
