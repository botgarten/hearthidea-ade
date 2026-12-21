//! Agent Client Protocol transport (https://agentclientprotocol.com): JSON-RPC 2.0 with one
//! message per line on the agent's stdin and stdout. Hearth is the client; the agent runs in
//! the same nono sandbox as a terminal session, only with pipes instead of a PTY.
//!
//! Claude Code and Codex speak protocols of their own; for them the connection hands every call
//! to an `Adapter` (`claude_sdk`, `codex_app`), which answers in ACP terms.

use crate::{claude_sdk, codex_app};
use hearth_core::{HearthError, HearthResult};
use hearth_sandbox::AgentKind;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// A message from the agent that is not the answer to one of ours.
#[derive(Debug, Clone)]
pub enum Incoming {
    Notification {
        method: String,
        params: Value,
    },
    Request {
        id: Value,
        method: String,
        params: Value,
    },
}

#[derive(Debug, Clone)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

impl RpcError {
    fn local(message: impl Into<String>) -> Self {
        RpcError {
            code: -32603,
            message: message.into(),
        }
    }

    /// ACP's `auth_required` error: the agent has no login.
    pub fn is_auth_required(&self) -> bool {
        let m = self.message.to_lowercase();
        self.code == -32000
            || m.contains("authenticat")
            || m.contains("not logged in")
            || m.contains("copilot login")
            || m.contains("/login")
    }
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

pub type Writer = Arc<Mutex<Option<ChildStdin>>>;
pub type Emit = Arc<dyn Fn(Incoming) + Send + Sync>;

/// Translates an agent's own protocol to ACP. The first four are Hearth's side of the
/// connection; `on_message` gets every line from the agent (on the reader thread, so it must
/// not wait for an answer), `ended` runs when its output closed.
pub trait Adapter: Send + Sync {
    fn request(&self, method: &str, params: Value) -> Result<Value, RpcError>;
    fn notify(&self, method: &str, params: Value);
    fn respond(&self, id: &Value, result: Value);
    fn respond_error(&self, id: &Value, code: i64, message: &str);
    fn on_message(&self, msg: Value);
    fn ended(&self);
}

type Pending = Mutex<HashMap<u64, mpsc::Sender<Result<Value, RpcError>>>>;

pub struct Connection {
    stdin: Writer,
    bridge: Option<Arc<dyn Adapter>>,
    child: Arc<Mutex<Child>>,
    next: AtomicU64,
    pending: Arc<Pending>,
}

/// stderr lines kept in the log file (the agent's own diagnostics; nono logs separately).
const LOG_LIMIT: u64 = 2 * 1024 * 1024;

impl Connection {
    /// Starts the prepared command. `on_message` runs on the reader thread for every
    /// notification and request; `on_exit` runs once after the agent closed its output.
    /// `kind` decides the protocol: ACP, or an adapter for the agent's own.
    pub fn spawn(
        launch: &hearth_sandbox::Launch,
        log: PathBuf,
        kind: AgentKind,
        on_message: impl Fn(Incoming) + Send + Sync + 'static,
        on_exit: impl FnOnce(Option<i32>) + Send + 'static,
    ) -> HearthResult<Arc<Self>> {
        let launch = &launch.piped();
        let mut cmd = Command::new(&launch.executable);
        cmd.args(&launch.arguments)
            .env_clear()
            .envs(&launch.environment)
            .current_dir(&launch.directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        hearth_core::env::no_window(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| HearthError::Io(e.to_string()))?;
        // Windows: the project's sandbox grants stay until the agent has ended.
        let lease = launch.lease.clone();
        let stdin = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| HearthError::Io("No stdout".into()))?;
        let stderr = child.stderr.take();
        let stdin: Writer = Arc::new(Mutex::new(stdin));
        let on_message: Emit = Arc::new(on_message);
        let bridge: Option<Arc<dyn Adapter>> = match kind {
            AgentKind::Claude => Some(claude_sdk::Bridge::new(stdin.clone(), on_message.clone(), &launch.agent_arguments())),
            AgentKind::Codex => Some(codex_app::Bridge::new(stdin.clone(), on_message.clone(), launch.sandboxed)),
            _ => None,
        };
        let conn = Arc::new(Connection {
            stdin,
            bridge: bridge.clone(),
            child: Arc::new(Mutex::new(child)),
            next: AtomicU64::new(1),
            pending: Arc::new(Mutex::new(HashMap::new())),
        });
        if let Some(mut err) = stderr {
            std::thread::Builder::new()
                .name("acp-stderr".into())
                .spawn(move || {
                    let mut file = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&log)
                        .ok();
                    let mut buf = [0u8; 8192];
                    while let Ok(n) = err.read(&mut buf) {
                        if n == 0 {
                            break;
                        }
                        if let Some(f) = file.as_mut() {
                            if f.metadata().map(|m| m.len() < LOG_LIMIT).unwrap_or(false) {
                                let _ = f.write_all(&buf[..n]);
                            }
                        }
                    }
                })
                .ok();
        }
        let pending = conn.pending.clone();
        let child = conn.child.clone();
        std::thread::Builder::new()
            .name("acp-reader".into())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    let Ok(msg) = serde_json::from_str::<Value>(line.trim()) else {
                        continue;
                    };
                    match &bridge {
                        Some(b) => b.on_message(msg),
                        None => dispatch(msg, &pending, &*on_message),
                    }
                }
                if let Some(b) = &bridge {
                    b.ended();
                }
                for (_, tx) in pending.lock().drain() {
                    let _ = tx.send(Err(RpcError::local("The agent has ended.")));
                }
                let code = child.lock().wait().ok().and_then(|s| s.code());
                drop(lease);
                on_exit(code);
            })
            .map_err(|e| HearthError::Io(e.to_string()))?;
        Ok(conn)
    }

    fn send(&self, msg: &Value) -> Result<(), RpcError> {
        let mut guard = self.stdin.lock();
        let stdin = guard
            .as_mut()
            .ok_or_else(|| RpcError::local("The agent is not running."))?;
        let mut line = serde_json::to_vec(msg).map_err(|e| RpcError::local(e.to_string()))?;
        line.push(b'\n');
        stdin
            .write_all(&line)
            .and_then(|_| stdin.flush())
            .map_err(|e| RpcError::local(e.to_string()))
    }

    /// Sends a request and waits for its answer (`None`: no time limit, as for a prompt turn).
    pub fn request(&self, method: &str, params: Value, timeout: Option<Duration>) -> Result<Value, RpcError> {
        if let Some(b) = &self.bridge {
            return b.request(method, params);
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.pending.lock().insert(id, tx);
        if let Err(e) = self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})) {
            self.pending.lock().remove(&id);
            return Err(e);
        }
        let answer = match timeout {
            Some(t) => rx
                .recv_timeout(t)
                .map_err(|_| RpcError::local(format!("The agent did not answer {method} in time."))),
            None => rx.recv().map_err(|_| RpcError::local("The agent has ended.")),
        };
        self.pending.lock().remove(&id);
        answer?
    }

    pub fn notify(&self, method: &str, params: Value) {
        if let Some(b) = &self.bridge {
            return b.notify(method, params);
        }
        let _ = self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    pub fn respond(&self, id: &Value, result: Value) {
        if let Some(b) = &self.bridge {
            return b.respond(id, result);
        }
        let _ = self.send(&json!({"jsonrpc": "2.0", "id": id, "result": result}));
    }

    pub fn respond_error(&self, id: &Value, code: i64, message: &str) {
        if let Some(b) = &self.bridge {
            return b.respond_error(id, code, message);
        }
        let _ = self.send(&json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}));
    }

    /// Closes stdin (agents end on EOF) and kills the process (nono ends the agent with it).
    pub fn kill(&self) {
        self.stdin.lock().take();
        let _ = self.child.lock().kill();
    }
}

fn dispatch(msg: Value, pending: &Pending, on_message: &dyn Fn(Incoming)) {
    let method = msg.get("method").and_then(Value::as_str).map(String::from);
    let id = msg.get("id").cloned().filter(|v| !v.is_null());
    match (method, id) {
        (Some(method), Some(id)) => on_message(Incoming::Request {
            id,
            method,
            params: msg.get("params").cloned().unwrap_or(Value::Null),
        }),
        (Some(method), None) => on_message(Incoming::Notification {
            method,
            params: msg.get("params").cloned().unwrap_or(Value::Null),
        }),
        (None, Some(id)) => {
            let Some(n) = id.as_u64() else { return };
            let Some(tx) = pending.lock().remove(&n) else {
                return;
            };
            let answer = match msg.get("error") {
                Some(e) => Err(RpcError {
                    code: e.get("code").and_then(Value::as_i64).unwrap_or(-32603),
                    message: e
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("Unknown error")
                        .to_string(),
                }),
                None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
            };
            let _ = tx.send(answer);
        }
        (None, None) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn cat_launch() -> hearth_sandbox::Launch {
        // `cat` echoes our requests back: each looks like a request from the agent.
        hearth_sandbox::Launch {
            executable: "/bin/cat".into(),
            arguments: vec![],
            environment: Default::default(),
            directory: "/".into(),
            sandboxed: false,
            lease: None,
        }
    }

    #[test]
    #[cfg(unix)]
    fn requests_notifications_and_exit() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let (etx, erx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let conn = Connection::spawn(
            &cat_launch(),
            dir.path().join("agent.log"),
            AgentKind::Copilot,
            move |m| {
                let tx = tx.lock();
                let _ = tx.send(m);
            },
            move |code| {
                let _ = etx.send(code);
            },
        )
        .unwrap();
        conn.notify("session/update", json!({"x": 1}));
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            Incoming::Notification { method, params } => {
                assert_eq!(method, "session/update");
                assert_eq!(params["x"], 1);
            }
            other => panic!("{other:?}"),
        }
        // The echo of a request arrives as a request; nobody answers it, so it times out.
        let err = conn
            .request("ping", json!({}), Some(Duration::from_millis(300)))
            .unwrap_err();
        assert!(err.message.contains("in time"));
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            Incoming::Request { .. }
        ));
        conn.kill();
        assert!(erx.recv_timeout(Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn answers_reach_the_waiting_request() {
        let pending: Pending = Mutex::new(HashMap::new());
        let (tx, rx) = mpsc::channel();
        pending.lock().insert(7, tx);
        dispatch(
            json!({"jsonrpc": "2.0", "id": 7, "result": {"ok": true}}),
            &pending,
            &|_| {},
        );
        assert_eq!(rx.recv().unwrap().unwrap()["ok"], true);
        let (tx, rx) = mpsc::channel();
        pending.lock().insert(8, tx);
        dispatch(
            json!({"jsonrpc": "2.0", "id": 8, "error": {"code": -32000, "message": "Authentication required"}}),
            &pending,
            &|_| {},
        );
        assert!(rx.recv().unwrap().unwrap_err().is_auth_required());
    }
}
