//! A JSON-RPC connection to one language server over stdio (LSP base protocol framing).

use hearth_core::{HearthError, HearthResult};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::Duration;
use tokio::sync::oneshot;

use crate::servers::LaunchSpec;

type Reply = Result<Value, String>;

pub struct Client {
    stdin: Mutex<ChildStdin>,
    child: Mutex<Child>,
    next_id: AtomicI64,
    pending: Mutex<HashMap<i64, oneshot::Sender<Reply>>>,
    alive: AtomicBool,
    root_uri: String,
    /// Settings by section (`yaml`, `java`, …), answered to `workspace/configuration`.
    pub settings: Mutex<Value>,
    /// The server's capabilities (from `initialize`).
    pub capabilities: Mutex<Value>,
    /// Open documents: uri → version the server has.
    pub docs: Mutex<HashMap<String, i64>>,
    /// Recent stderr lines, for error messages when the server dies.
    stderr: Mutex<Vec<String>>,
}

/// Writes one framed message.
pub fn write_message(w: &mut impl Write, msg: &Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(msg)?;
    write!(w, "Content-Length: {}\r\n\r\n", body.len())?;
    w.write_all(&body)?;
    w.flush()
}

/// Reads one framed message; `None` at the end of the stream.
pub fn read_message(r: &mut impl BufRead) -> std::io::Result<Option<Value>> {
    let mut len: Option<usize> = None;
    let mut line = String::new();
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let l = line.trim_end();
        if l.is_empty() {
            if len.is_some() {
                break;
            }
            continue;
        }
        if let Some((k, v)) = l.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            len = v.trim().parse().ok();
        }
    }
    let len = len.unwrap_or(0);
    if len > 256 << 20 {
        return Err(std::io::Error::other("message too large"));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

impl Client {
    pub fn spawn(spec: &LaunchSpec, root: &str, root_uri: String) -> HearthResult<Arc<Client>> {
        let mut child = Command::new(&spec.program)
            .args(&spec.args)
            .current_dir(root)
            .env("PATH", hearth_core::env::path_value(&[]))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .map_err(|e| HearthError::Io(format!("Can't start {}: {e}", spec.program.display())))?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let client = Arc::new(Client {
            stdin: Mutex::new(stdin),
            child: Mutex::new(child),
            next_id: AtomicI64::new(1),
            pending: Mutex::new(HashMap::new()),
            alive: AtomicBool::new(true),
            root_uri,
            settings: Mutex::new(Value::Null),
            capabilities: Mutex::new(Value::Null),
            docs: Mutex::new(HashMap::new()),
            stderr: Mutex::new(vec![]),
        });
        let weak = Arc::downgrade(&client);
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            while let Ok(Some(msg)) = read_message(&mut r) {
                let Some(c) = weak.upgrade() else { return };
                c.dispatch(msg);
            }
            if let Some(c) = weak.upgrade() {
                c.died();
            }
        });
        let weak = Arc::downgrade(&client);
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines() {
                let Ok(line) = line else { break };
                let Some(c) = weak.upgrade() else { return };
                let mut e = c.stderr.lock();
                e.push(line);
                if e.len() > 20 {
                    e.remove(0);
                }
            }
        });
        Ok(client)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    fn died(&self) {
        self.alive.store(false, Ordering::SeqCst);
        let msg = self.last_error();
        for (_, tx) in self.pending.lock().drain() {
            let _ = tx.send(Err(msg.clone()));
        }
    }

    /// A message for a server that stopped, with the end of its stderr.
    pub fn last_error(&self) -> String {
        let tail = self
            .stderr
            .lock()
            .iter()
            .rev()
            .take(3)
            .rev()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        if tail.is_empty() {
            "The language server stopped.".into()
        } else {
            format!("The language server stopped: {tail}")
        }
    }

    fn write(&self, msg: &Value) -> HearthResult<()> {
        if !self.is_alive() {
            return Err(HearthError::invalid(self.last_error()));
        }
        write_message(&mut *self.stdin.lock(), msg).map_err(|e| {
            self.alive.store(false, Ordering::SeqCst);
            HearthError::Io(format!("Language server: {e}"))
        })
    }

    pub fn notify(&self, method: &str, params: Value) -> HearthResult<()> {
        self.write(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    pub async fn request(&self, method: &str, params: Value, timeout: Duration) -> HearthResult<Value> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().insert(id, tx);
        if let Err(e) = self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})) {
            self.pending.lock().remove(&id);
            return Err(e);
        }
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(Ok(v))) => Ok(v),
            Ok(Ok(Err(e))) => Err(HearthError::invalid(e)),
            Ok(Err(_)) => Err(HearthError::invalid(self.last_error())),
            Err(_) => {
                self.pending.lock().remove(&id);
                let _ = self.notify("$/cancelRequest", json!({"id": id}));
                Err(HearthError::invalid(format!(
                    "The language server didn't answer {method} in time."
                )))
            }
        }
    }

    fn dispatch(&self, msg: Value) {
        if std::env::var_os("HEARTH_LSP_TRACE").is_some() {
            eprintln!("<- {}", msg.to_string().chars().take(400).collect::<String>());
        }
        let method = msg.get("method").and_then(Value::as_str);
        let id = msg.get("id").cloned();
        match (method, id) {
            // A response to one of our requests.
            (None, Some(id)) => {
                let Some(id) = id.as_i64() else { return };
                let Some(tx) = self.pending.lock().remove(&id) else {
                    return;
                };
                let reply = match msg.get("error") {
                    Some(e) => Err(e
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("Language server error")
                        .to_string()),
                    None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                };
                let _ = tx.send(reply);
            }
            // A request from the server: answer what a simple client can, decline the rest.
            (Some(method), Some(id)) => {
                let params = msg.get("params").cloned().unwrap_or(Value::Null);
                let reply = match method {
                    "workspace/configuration" => {
                        let settings = self.settings.lock();
                        let items = params
                            .get("items")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        Ok(Value::Array(
                            items
                                .iter()
                                .map(|i| section(&settings, i.get("section").and_then(Value::as_str)))
                                .collect(),
                        ))
                    }
                    "workspace/workspaceFolders" => Ok(
                        json!([{"uri": self.root_uri, "name": self.root_uri.rsplit('/').next().unwrap_or("")}]),
                    ),
                    "window/workDoneProgress/create"
                    | "client/registerCapability"
                    | "client/unregisterCapability"
                    | "window/showMessageRequest" => Ok(Value::Null),
                    "workspace/applyEdit" => Ok(json!({"applied": false})),
                    _ => Err(json!({"code": -32601, "message": format!("{method} is not supported")})),
                };
                let msg = match reply {
                    Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                    Err(error) => json!({"jsonrpc": "2.0", "id": id, "error": error}),
                };
                let _ = self.write(&msg);
            }
            // Notifications (diagnostics, logs, progress) aren't used yet.
            _ => {}
        }
    }

    /// Asks the server to exit, then kills it.
    pub fn shutdown(self: &Arc<Self>) {
        let me = self.clone();
        std::thread::spawn(move || {
            if me.is_alive() {
                let _ = me.write(&json!({"jsonrpc": "2.0", "id": 0, "method": "shutdown", "params": null}));
                std::thread::sleep(Duration::from_millis(300));
                let _ = me.notify("exit", Value::Null);
                std::thread::sleep(Duration::from_millis(700));
            }
            me.kill();
        });
    }

    pub fn kill(&self) {
        self.alive.store(false, Ordering::SeqCst);
        let mut child = self.child.lock();
        if matches!(child.try_wait(), Ok(None)) {
            // The server's own children (tsserver, gopls workers) are in its process group.
            kill_group(child.id());
            let _ = child.kill();
        }
        let _ = child.wait();
    }
}

/// A dotted section (`yaml.schemaStore`) of the settings; everything for no section.
pub fn section(settings: &Value, name: Option<&str>) -> Value {
    let Some(name) = name.filter(|n| !n.is_empty()) else {
        return settings.clone();
    };
    name.split('.')
        .try_fold(settings, |v, k| v.get(k))
        .cloned()
        .unwrap_or(Value::Null)
}

fn kill_group(pid: u32) {
    let _ = Command::new("/bin/kill")
        .args(["-TERM", &format!("-{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

impl Drop for Client {
    fn drop(&mut self) {
        let child = self.child.get_mut();
        if matches!(child.try_wait(), Ok(None)) {
            kill_group(child.id());
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framing_round_trips() {
        let mut buf = vec![];
        write_message(&mut buf, &json!({"a": "ü"})).unwrap();
        write_message(&mut buf, &json!([1, 2])).unwrap();
        let mut r = std::io::Cursor::new(buf);
        assert_eq!(read_message(&mut r).unwrap(), Some(json!({"a": "ü"})));
        assert_eq!(read_message(&mut r).unwrap(), Some(json!([1, 2])));
        assert_eq!(read_message(&mut r).unwrap(), None);
    }

    #[test]
    fn configuration_sections() {
        let s = json!({"yaml": {"schemaStore": {"enable": true}}});
        assert_eq!(section(&s, Some("yaml.schemaStore.enable")), json!(true));
        assert_eq!(
            section(&s, Some("yaml")),
            json!({"schemaStore": {"enable": true}})
        );
        assert_eq!(section(&s, Some("java")), Value::Null);
        assert_eq!(section(&s, None), s);
    }

    #[test]
    fn reads_extra_headers() {
        let body = r#"{"x":1}"#;
        let raw = format!(
            "Content-Type: application/vscode-jsonrpc; charset=utf-8\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        );
        let mut r = std::io::Cursor::new(raw.into_bytes());
        assert_eq!(read_message(&mut r).unwrap(), Some(json!({"x": 1})));
    }
}
