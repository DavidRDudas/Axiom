//! Read cancellation notifications while the worker handles requests in order.
use super::*;
use std::sync::{Arc, Mutex, atomic::Ordering, mpsc};

type Active = Mutex<BTreeMap<String, Arc<AtomicBool>>>;
enum Message {
    Request(Value, Option<(String, Arc<AtomicBool>)>),
    Error(Value),
}
fn read(
    mut input: impl BufRead,
    send: mpsc::SyncSender<Message>,
    active: &Active,
) -> io::Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = (&mut input)
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            break;
        }
        let msg = if n as u64 > MAX_LINE {
            if !line.ends_with(b"\n") {
                input.skip_until(b'\n')?;
            }
            Message::Error(failure(&Value::Null, -32600, "Request exceeds 4 MiB"))
        } else if let Ok(r) = serde_json::from_slice::<Value>(&line) {
            if r["jsonrpc"] == "2.0"
                && r["method"] == "notifications/cancelled"
                && r.get("id").is_none()
            {
                if let Some(token) = active
                    .lock()
                    .unwrap()
                    .get(&r["params"]["requestId"].to_string())
                {
                    token.store(true, Ordering::Relaxed);
                }
                continue;
            }
            let token = if r["method"] == "tools/call"
                && r["params"]["name"] == "render_preview"
                && !r["id"].is_null()
            {
                let key = r["id"].to_string();
                let token = Arc::new(AtomicBool::new(false));
                let mut map = active.lock().unwrap();
                if map.contains_key(&key) {
                    drop(map);
                    if send
                        .send(Message::Error(failure(
                            &r["id"],
                            -32600,
                            "Duplicate pending preview ID",
                        )))
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                map.insert(key.clone(), token.clone());
                Some((key, token))
            } else {
                None
            };
            Message::Request(r, token)
        } else {
            Message::Error(failure(&Value::Null, -32700, "Parse error"))
        };
        if send.send(msg).is_err() {
            break;
        }
    }
    Ok(())
}

fn worker(mut out: impl Write, queue: mpsc::Receiver<Message>, active: &Active) -> io::Result<()> {
    let mut server = Server::default();
    let never = AtomicBool::new(false);
    for msg in queue {
        let reply = match msg {
            Message::Error(r) => Some(r),
            Message::Request(r, None) => server.dispatch(r, &never),
            Message::Request(r, Some((id, flag))) => {
                let result = if flag.load(Ordering::Relaxed) {
                    None
                } else {
                    server.dispatch(r, &flag)
                };
                active.lock().unwrap().remove(&id);
                if flag.load(Ordering::Relaxed) {
                    continue;
                }
                result
            }
        };
        if let Some(value) = reply {
            let mut line = serde_json::to_vec(&value)?;
            line.push(b'\n');
            out.write_all(&line)?;
            out.flush()?;
        }
    }
    Ok(())
}

/// One bounded JSON message per line. Only the worker can publish model changes.
pub fn serve(input: impl BufRead, output: impl Write + Send) -> io::Result<()> {
    let active = Active::default();
    std::thread::scope(|scope| {
        let (send, rx) = mpsc::sync_channel(8);
        let worker = scope.spawn(|| worker(output, rx, &active));
        let result = read(input, send, &active);
        worker
            .join()
            .map_err(|_| io::Error::other("MCP worker stopped"))??;
        result
    })
}
