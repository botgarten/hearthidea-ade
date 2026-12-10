//! Debugger sessions over the Debug Adapter Protocol (DAP). For Java the adapter is
//! java-debug running inside jdtls: it listens on a local TCP port and attaches to the JVM's
//! JDWP agent. The UI drives a session with plain DAP requests (a fixed list) and gets every
//! adapter event as a `DebugEvent`.

use hearth_core::{HearthError, HearthResult};
use hearth_lsp::client::{read_message, write_message};
use parking_lot::{Condvar, Mutex};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::BufReader;
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugEvent {
    pub session: String,
    /// The DAP event (`stopped`, `continued`, `output`, `breakpoint`, `terminated`, …), plus
    /// `breakpoints` (verified state after setting a file's breakpoints).
    pub event: String,
    pub body: Value,
}

/// Breakpoints of one file, as DAP `SourceBreakpoint`s (`{line, condition?}`).
#[derive(Debug, Clone, Deserialize)]
pub struct FileBreakpoints {
    pub path: String,
    pub breakpoints: Vec<Value>,
}

/// Requests the UI may send to a running session.
const ALLOWED: &[&str] = &[
    "threads", "stackTrace", "scopes", "variables", "evaluate", "continue", "next", "stepIn", "stepOut", "pause",
    "setBreakpoints", "setExceptionBreakpoints", "setVariable", "exceptionInfo", "source", "disconnect",
];

type Reply = Result<Value, String>;

struct Session {
    id: String,
    writer: Mutex<TcpStream>,
    seq: AtomicI64,
    pending: Mutex<HashMap<i64, mpsc::Sender<Reply>>>,
    alive: AtomicBool,
    initialized: (Mutex<bool>, Condvar),
}

impl Session {
    fn send(&self, command: &str, arguments: Value) -> HearthResult<mpsc::Receiver<Reply>> {
        if !self.alive.load(Ordering::SeqCst) {
            return Err(HearthError::invalid("The debug session has ended."));
        }
        let seq = self.seq.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        self.pending.lock().insert(seq, tx);
        let msg = json!({"seq": seq, "type": "request", "command": command, "arguments": arguments});
        write_message(&mut *self.writer.lock(), &msg).map_err(|e| HearthError::Io(format!("Debugger: {e}")))?;
        Ok(rx)
    }

    fn wait(rx: mpsc::Receiver<Reply>, command: &str, timeout: Duration) -> HearthResult<Value> {
        match rx.recv_timeout(timeout) {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => Err(HearthError::invalid(e)),
            Err(_) => Err(HearthError::invalid(format!("The debugger didn't answer “{command}”."))),
        }
    }

    fn request(&self, command: &str, arguments: Value, timeout: Duration) -> HearthResult<Value> {
        Self::wait(self.send(command, arguments)?, command, timeout)
    }

    fn close(&self) {
        self.alive.store(false, Ordering::SeqCst);
        let _ = self.writer.lock().shutdown(Shutdown::Both);
        for (_, tx) in self.pending.lock().drain() {
            let _ = tx.send(Err("The debug session has ended.".into()));
        }
        let (m, cv) = &self.initialized;
        *m.lock() = true;
        cv.notify_all();
    }
}

pub struct Debugger {
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    sink: Box<dyn Fn(DebugEvent) + Send + Sync>,
}

impl Debugger {
    pub fn new(sink: impl Fn(DebugEvent) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self { sessions: Mutex::new(HashMap::new()), sink: Box::new(sink) })
    }

    fn emit(&self, session: &str, event: &str, body: Value) {
        (self.sink)(DebugEvent { session: session.into(), event: event.into(), body });
    }

    /// Connects to the adapter on `dap_port`, attaches it to the JVM listening on `jdwp_port`,
    /// sets the breakpoints and lets the program run. Blocking; returns the session id.
    pub fn attach_java(self: &Arc<Self>, dap_port: u16, jdwp_port: u16, project: Option<String>, breakpoints: Vec<FileBreakpoints>) -> HearthResult<String> {
        let addr = SocketAddr::from(([127, 0, 0, 1], dap_port));
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(10)).map_err(|e| HearthError::Io(format!("Can't reach the debug adapter: {e}")))?;
        let reader = stream.try_clone()?;
        let s = Arc::new(Session {
            id: format!("d{}", uuid::Uuid::new_v4().simple()),
            writer: Mutex::new(stream),
            seq: AtomicI64::new(1),
            pending: Mutex::new(HashMap::new()),
            alive: AtomicBool::new(true),
            initialized: (Mutex::new(false), Condvar::new()),
        });
        self.sessions.lock().insert(s.id.clone(), s.clone());
        self.spawn_reader(s.clone(), reader);

        let result = (|| -> HearthResult<()> {
            s.request(
                "initialize",
                json!({
                    "clientID": "hearthidea", "clientName": "HearthIDEA", "adapterID": "java", "locale": "en",
                    "linesStartAt1": true, "columnsStartAt1": true, "pathFormat": "path",
                    "supportsVariableType": true, "supportsVariablePaging": false, "supportsRunInTerminalRequest": false,
                }),
                Duration::from_secs(30),
            )?;
            let mut args = json!({"type": "java", "request": "attach", "name": "Attach", "hostName": "127.0.0.1", "port": jdwp_port, "timeout": 30000});
            if let Some(p) = project {
                args["projectName"] = json!(p);
            }
            let attach = s.send("attach", args)?;
            // DAP: breakpoints go in between the `initialized` event and `configurationDone`.
            {
                let (m, cv) = &s.initialized;
                let mut done = m.lock();
                if !*done {
                    cv.wait_for(&mut done, Duration::from_secs(60));
                }
            }
            for f in breakpoints {
                self.set_breakpoints(&s, &f.path, f.breakpoints);
            }
            s.request("configurationDone", json!({}), Duration::from_secs(30))?;
            Session::wait(attach, "attach", Duration::from_secs(60))?;
            Ok(())
        })();
        match result {
            Ok(()) => Ok(s.id.clone()),
            Err(e) => {
                self.stop(&s.id);
                Err(e)
            }
        }
    }

    fn set_breakpoints(&self, s: &Session, path: &str, breakpoints: Vec<Value>) {
        let name = path.rsplit('/').next().unwrap_or(path);
        let r = s.request("setBreakpoints", json!({"source": {"path": path, "name": name}, "breakpoints": breakpoints}), Duration::from_secs(30));
        let body = match r {
            Ok(v) => json!({"path": path, "breakpoints": v["breakpoints"]}),
            Err(e) => json!({"path": path, "error": e.to_string()}),
        };
        self.emit(&s.id, "breakpoints", body);
    }

    fn spawn_reader(self: &Arc<Self>, s: Arc<Session>, stream: TcpStream) {
        let me = Arc::downgrade(self);
        std::thread::spawn(move || {
            let mut r = BufReader::new(stream);
            while let Ok(Some(msg)) = read_message(&mut r) {
                let Some(me) = me.upgrade() else { return };
                match msg["type"].as_str() {
                    Some("response") => {
                        let seq = msg["request_seq"].as_i64().unwrap_or(-1);
                        if let Some(tx) = s.pending.lock().remove(&seq) {
                            let reply = if msg["success"].as_bool().unwrap_or(false) {
                                Ok(msg.get("body").cloned().unwrap_or(Value::Null))
                            } else {
                                let detail = msg["body"]["error"]["format"].as_str().or(msg["message"].as_str()).unwrap_or("The debugger refused the request.");
                                Err(detail.to_string())
                            };
                            let _ = tx.send(reply);
                        }
                    }
                    Some("event") => {
                        let event = msg["event"].as_str().unwrap_or_default();
                        if event == "initialized" {
                            let (m, cv) = &s.initialized;
                            *m.lock() = true;
                            cv.notify_all();
                        }
                        me.emit(&s.id, event, msg.get("body").cloned().unwrap_or(Value::Null));
                    }
                    Some("request") => {
                        // Reverse requests (runInTerminal, startDebugging): not supported.
                        let reply = json!({"seq": 0, "type": "response", "request_seq": msg["seq"], "success": false, "command": msg["command"], "message": "Not supported"});
                        let _ = write_message(&mut *s.writer.lock(), &reply);
                    }
                    _ => {}
                }
            }
            s.close();
            if let Some(me) = me.upgrade() {
                me.sessions.lock().remove(&s.id);
                me.emit(&s.id, "terminated", Value::Null);
            }
        });
    }

    /// A DAP request from the UI (only the commands in `ALLOWED`).
    pub fn request(&self, session: &str, command: &str, arguments: Value) -> HearthResult<Value> {
        if !ALLOWED.contains(&command) {
            return Err(HearthError::invalid(format!("Debugger request “{command}” is not allowed.")));
        }
        let s = self.sessions.lock().get(session).cloned().ok_or_else(|| HearthError::not_found("The debug session has ended."))?;
        if command == "setBreakpoints" {
            let path = arguments["source"]["path"].as_str().unwrap_or_default().to_string();
            let bps = arguments["breakpoints"].as_array().cloned().unwrap_or_default();
            self.set_breakpoints(&s, &path, bps);
            return Ok(Value::Null);
        }
        s.request(command, arguments, Duration::from_secs(if command == "evaluate" { 60 } else { 30 }))
    }

    /// Detaches (the program keeps running) and closes the session.
    pub fn stop(&self, session: &str) {
        let s = self.sessions.lock().get(session).cloned();
        if let Some(s) = s {
            let _ = s.request("disconnect", json!({"terminateDebuggee": false}), Duration::from_secs(3));
            s.close();
        }
    }

    pub fn stop_all(&self) {
        let ids: Vec<String> = self.sessions.lock().keys().cloned().collect();
        for id in ids {
            self.stop(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A fake adapter: answers the attach sequence the way java-debug does.
    fn fake_adapter(listener: TcpListener) -> std::thread::JoinHandle<Vec<String>> {
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut w = stream.try_clone().unwrap();
            let mut r = BufReader::new(stream);
            let mut seen = vec![];
            let mut seq = 100;
            let mut reply = |w: &mut TcpStream, req: &Value, body: Value| {
                seq += 1;
                write_message(w, &json!({"seq": seq, "type": "response", "request_seq": req["seq"], "success": true, "command": req["command"], "body": body})).unwrap();
            };
            let mut attach = Value::Null;
            while let Ok(Some(req)) = read_message(&mut r) {
                let cmd = req["command"].as_str().unwrap().to_string();
                seen.push(cmd.clone());
                match cmd.as_str() {
                    "initialize" => reply(&mut w, &req, json!({"supportsConfigurationDoneRequest": true})),
                    "attach" => {
                        attach = req.clone();
                        write_message(&mut w, &json!({"seq": 1, "type": "event", "event": "initialized"})).unwrap();
                    }
                    "setBreakpoints" => {
                        let n = req["arguments"]["breakpoints"].as_array().unwrap().len();
                        reply(&mut w, &req, json!({"breakpoints": vec![json!({"verified": true}); n]}));
                    }
                    "configurationDone" => {
                        reply(&mut w, &req, Value::Null);
                        reply(&mut w, &attach, Value::Null);
                    }
                    "threads" => reply(&mut w, &req, json!({"threads": [{"id": 1, "name": "main"}]})),
                    "disconnect" => {
                        reply(&mut w, &req, Value::Null);
                        break;
                    }
                    _ => {}
                }
            }
            seen
        })
    }

    #[test]
    fn attaches_sets_breakpoints_and_relays_requests() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let adapter = fake_adapter(listener);
        let events = Arc::new(Mutex::new(Vec::<DebugEvent>::new()));
        let ev = events.clone();
        let d = Debugger::new(move |e| ev.lock().push(e));
        let bps = vec![FileBreakpoints { path: "/p/src/Main.java".into(), breakpoints: vec![json!({"line": 12})] }];
        let id = d.attach_java(port, 5005, None, bps).unwrap();
        assert_eq!(d.request(&id, "threads", json!({})).unwrap()["threads"][0]["name"], "main");
        assert!(d.request(&id, "launch", json!({})).is_err(), "only listed requests pass");
        d.stop(&id);
        assert_eq!(adapter.join().unwrap(), ["initialize", "attach", "setBreakpoints", "configurationDone", "threads", "disconnect"]);
        let ev = events.lock();
        let bp = ev.iter().find(|e| e.event == "breakpoints").unwrap();
        assert_eq!((bp.body["path"].as_str(), bp.body["breakpoints"][0]["verified"].as_bool()), (Some("/p/src/Main.java"), Some(true)));
    }
}
