//! Codex as a chat session: `codex app-server` speaks JSON-RPC on stdin/stdout (threads, turns
//! and items; the protocol of Codex' own IDE extension). This bridge translates it to the ACP
//! calls and updates the rest of Hearth already understands, like `claude_sdk` does for Claude.
//!
//! Codex' own command sandbox is Seatbelt, which can't be nested: inside nono it is told that
//! an external sandbox is in place. Without nono it keeps its own (`workspace-write`).
//!
//! Protocol types: `codex app-server generate-ts --out <dir>`.

use crate::acp::{Adapter, Emit, Incoming, RpcError, Writer};
use parking_lot::Mutex;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const CALL_TIMEOUT: Duration = Duration::from_secs(30);
const OPEN_TIMEOUT: Duration = Duration::from_secs(150);
const MAX_TITLE: usize = 160;
/// Live command output kept per command, and how often it is passed on.
const MAX_LIVE: usize = 16 * 1024;
const LIVE_EVERY: Duration = Duration::from_millis(200);

/// Approval modes. "accept-edits" is the bridge's own: Codex asks, Hearth accepts file changes
/// inside the project.
const MODES: [(&str, &str, &str); 3] = [
    ("ask", "Ask", "Asks before edits and commands."),
    ("accept-edits", "Accept edits", "Edits files without asking; asks before commands."),
    ("auto", "Auto", "Works without asking, within the sandbox."),
];

/// An approval or question Hearth shows, waiting for the person.
enum Open {
    /// Commands and file changes.
    Decision,
    Permissions(Value),
    /// An MCP server's elicitation; `form`: with fields, otherwise a plain yes or no.
    Elicitation { form: bool },
    /// `request_user_input`: question IDs.
    Input(Vec<String>),
}

type Answer = Result<Value, RpcError>;

struct State {
    pending: HashMap<u64, mpsc::Sender<Answer>>,
    thread: String,
    cwd: String,
    models: Vec<Value>,
    model: String,
    effort: String,
    mode: String,
    /// The running turn: who waits for its end, its ID once known, and whether it was stopped.
    turn: Option<mpsc::Sender<Answer>>,
    turn_id: Option<String>,
    cancelled: bool,
    /// Requests from Codex by the number Hearth got: Codex' ID and what it asked.
    open: HashMap<u64, (Value, Open)>,
    /// Items whose text arrived as deltas (the completed item repeats it).
    streamed: HashSet<String>,
    /// Kind and key of the text written last: a new message starts a new paragraph.
    last_text: Option<(&'static str, String)>,
    /// File changes by item: approvals name only the item.
    changes: HashMap<String, Value>,
    /// Output of running commands, and when it was last passed on.
    live: HashMap<String, (String, Instant)>,
    /// Tool calls shown as running: closed when the turn ends without them.
    running: HashSet<String>,
    ended: bool,
}

pub struct Bridge {
    w: Writer,
    emit: Emit,
    /// The process runs inside nono.
    sandboxed: bool,
    next: AtomicU64,
    st: Mutex<State>,
}

impl Bridge {
    pub fn new(w: Writer, emit: Emit, sandboxed: bool) -> Arc<Self> {
        Arc::new(Bridge {
            w,
            emit,
            sandboxed,
            next: AtomicU64::new(1),
            st: Mutex::new(State {
                pending: HashMap::new(),
                thread: String::new(),
                cwd: String::new(),
                models: vec![],
                model: String::new(),
                effort: String::new(),
                mode: "ask".into(),
                turn: None,
                turn_id: None,
                cancelled: false,
                open: HashMap::new(),
                streamed: HashSet::new(),
                last_text: None,
                changes: HashMap::new(),
                live: HashMap::new(),
                running: HashSet::new(),
                ended: false,
            }),
        })
    }

    fn write(&self, msg: &Value) -> Result<(), RpcError> {
        let mut guard = self.w.lock();
        let stdin = guard.as_mut().ok_or_else(|| local("The agent is not running."))?;
        let mut line = serde_json::to_vec(msg).map_err(|e| local(e.to_string()))?;
        line.push(b'\n');
        stdin
            .write_all(&line)
            .and_then(|_| stdin.flush())
            .map_err(|e| local(e.to_string()))
    }

    fn update(&self, update: Value) {
        let thread = self.st.lock().thread.clone();
        (self.emit)(Incoming::Notification {
            method: "session/update".into(),
            params: json!({"sessionId": thread, "update": update}),
        });
    }

    /// Sends a request and waits for its answer. Never on the reader thread: it arrives there.
    fn call(&self, method: &str, params: Value, timeout: Duration) -> Answer {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        {
            let mut st = self.st.lock();
            if st.ended {
                return Err(local("The agent has ended."));
            }
            st.pending.insert(id, tx);
        }
        let answer = self
            .write(&json!({"id": id, "method": method, "params": params}))
            .and_then(|_| {
                rx.recv_timeout(timeout)
                    .map_err(|_| local(format!("Codex did not answer {method} in time.")))?
            });
        self.st.lock().pending.remove(&id);
        answer
    }

    // ---- Session ----

    fn approval_policy(&self, mode: &str) -> &'static str {
        match mode {
            "auto" if self.sandboxed => "never",
            "auto" => "on-request",
            _ => "untrusted",
        }
    }

    fn open_thread(&self, params: &Value) -> Answer {
        let account = self.call("account/read", json!({}), CALL_TIMEOUT)?;
        if account.get("account").is_none_or(Value::is_null)
            && account.get("requiresOpenaiAuth").and_then(Value::as_bool) == Some(true)
        {
            return Err(auth("Codex is not logged in."));
        }
        let cwd = str_of(params, "cwd").to_string();
        let mut p = json!({
            "cwd": cwd,
            "approvalPolicy": self.approval_policy(&self.st.lock().mode),
            "sandbox": if self.sandboxed { "danger-full-access" } else { "workspace-write" },
        });
        let resume = params.get("sessionId").and_then(Value::as_str);
        let res = match resume {
            Some(id) => {
                p["threadId"] = id.into();
                self.call("thread/resume", p, OPEN_TIMEOUT)?
            }
            None => self.call("thread/start", p, OPEN_TIMEOUT)?,
        };
        let thread = res
            .pointer("/thread/id")
            .and_then(Value::as_str)
            .ok_or_else(|| local("Codex returned no thread."))?
            .to_string();
        let models = self
            .call("model/list", json!({"limit": 100}), CALL_TIMEOUT)
            .ok()
            .and_then(|r| r.get("data").and_then(Value::as_array).cloned())
            .unwrap_or_default();
        {
            let mut st = self.st.lock();
            st.thread = thread.clone();
            st.cwd = cwd;
            st.models = models;
            st.model = str_of(&res, "model").into();
            st.effort = str_of(&res, "reasoningEffort").into();
            if st.effort.is_empty() {
                st.effort = default_effort(&st.models, &st.model);
            }
        }
        if resume.is_some() {
            for item in list(&res, "/thread/turns").flat_map(|t| list(t, "/items")) {
                self.item(item, true, true);
            }
            self.st.lock().last_text = None;
        }
        self.update(json!({"sessionUpdate": "available_commands_update", "availableCommands": [
            {"name": "review", "description": "Reviews the uncommitted changes."},
            {"name": "compact", "description": "Summarizes the conversation to free up context."},
        ]}));
        Ok(json!({"sessionId": thread, "configOptions": self.options()}))
    }

    fn options(&self) -> Vec<Value> {
        let st = self.st.lock();
        let modes: Vec<Value> = MODES
            .iter()
            .map(|(id, name, desc)| json!({"value": id, "name": name, "description": desc}))
            .collect();
        let mut out = vec![json!({
            "id": "mode", "name": "Mode", "category": "mode", "type": "select",
            "currentValue": st.mode, "options": modes,
        })];
        let models: Vec<Value> = st
            .models
            .iter()
            .filter(|m| m.get("hidden").and_then(Value::as_bool) != Some(true) || str_of(m, "model") == st.model)
            .map(|m| json!({"value": str_of(m, "model"), "name": str_of(m, "displayName"), "description": str_of(m, "description")}))
            .collect();
        if !models.is_empty() {
            out.push(json!({
                "id": "model", "name": "Model", "category": "model", "type": "select",
                "currentValue": st.model, "options": models,
            }));
        }
        let efforts: Vec<Value> = efforts_of(&st.models, &st.model)
            .map(|e| json!({"value": str_of(e, "reasoningEffort"), "name": title_case(str_of(e, "reasoningEffort")), "description": str_of(e, "description")}))
            .collect();
        if !efforts.is_empty() {
            out.push(json!({
                "id": "effort", "name": "Effort", "category": "thought_level", "type": "select",
                "currentValue": st.effort, "options": efforts,
            }));
        }
        out
    }

    /// Settings apply to the next turn: Codex takes them with `turn/start`.
    fn set_option(&self, option: &str, value: &str) -> Answer {
        {
            let mut st = self.st.lock();
            match option {
                "mode" if MODES.iter().any(|(id, ..)| *id == value) => st.mode = value.into(),
                "model" => {
                    st.model = value.into();
                    // Keep the effort only when the new model offers it.
                    if !efforts_of(&st.models, value).any(|e| str_of(e, "reasoningEffort") == st.effort) {
                        st.effort = default_effort(&st.models, value);
                    }
                }
                "effort" => st.effort = value.into(),
                _ => return Err(RpcError { code: -32602, message: "Unknown setting.".into() }),
            }
        }
        Ok(json!({"configOptions": self.options()}))
    }

    // ---- Turns ----

    fn prompt(&self, params: &Value) -> Answer {
        let text = &prompt_text(params);
        let (tx, rx) = mpsc::channel();
        let (method, params) = {
            let mut st = self.st.lock();
            if st.ended {
                return Err(local("The agent has ended."));
            }
            st.turn = Some(tx);
            st.turn_id = None;
            st.cancelled = false;
            st.last_text = None;
            match text.trim() {
                "/compact" => ("thread/compact/start", json!({"threadId": st.thread})),
                "/review" => ("review/start", json!({"threadId": st.thread, "target": {"type": "uncommittedChanges"}, "delivery": "inline"})),
                _ => {
                    let sandbox = if self.sandboxed {
                        json!({"type": "externalSandbox", "networkAccess": "enabled"})
                    } else {
                        json!({"type": "workspaceWrite", "writableRoots": [], "networkAccess": false, "excludeTmpdirEnvVar": false, "excludeSlashTmp": false})
                    };
                    let mut p = json!({
                        "threadId": st.thread,
                        "input": input(params),
                        "approvalPolicy": self.approval_policy(&st.mode),
                        "sandboxPolicy": sandbox,
                    });
                    if !st.model.is_empty() {
                        p["model"] = st.model.clone().into();
                    }
                    if !st.effort.is_empty() {
                        p["effort"] = st.effort.clone().into();
                    }
                    ("turn/start", p)
                }
            }
        };
        if let Err(e) = self.call(method, params, OPEN_TIMEOUT) {
            self.st.lock().turn = None;
            return Err(e);
        }
        rx.recv().map_err(|_| local("The agent has ended."))?
    }

    fn steer(&self, params: &Value) -> Answer {
        let (thread, turn) = {
            let st = self.st.lock();
            (st.thread.clone(), st.turn_id.clone())
        };
        let again = Ok(json!({"outcome": "promptRequired"}));
        let Some(turn) = turn else { return again };
        let res = self.call(
            "turn/steer",
            json!({"threadId": thread, "input": input(params), "expectedTurnId": turn}),
            CALL_TIMEOUT,
        );
        match res {
            Ok(_) => Ok(json!({"outcome": "injected"})),
            // It ended in the meantime.
            Err(_) if self.st.lock().turn_id.as_deref() != Some(&turn) => again,
            Err(e) => Err(e),
        }
    }

    /// Stops the running turn. Doesn't wait: also called from the reader thread.
    fn interrupt(&self) {
        let (thread, turn) = {
            let st = self.st.lock();
            (st.thread.clone(), st.turn_id.clone())
        };
        // Not started yet: `turn/started` comes back here.
        let Some(turn) = turn else { return };
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let _ = self.write(&json!({"id": id, "method": "turn/interrupt", "params": {"threadId": thread, "turnId": turn}}));
    }

    fn turn_completed(&self, turn: &Value) {
        let left: Vec<String> = self.st.lock().running.drain().collect();
        for id in left {
            self.update(json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "status": "failed"}));
        }
        let (tx, cancelled) = {
            let mut st = self.st.lock();
            st.turn_id = None;
            st.streamed.clear();
            st.changes.clear();
            st.live.clear();
            st.last_text = None;
            (st.turn.take(), std::mem::take(&mut st.cancelled))
        };
        let Some(tx) = tx else { return };
        let answer = match str_of(turn, "status") {
            "interrupted" => Ok(json!({"stopReason": "cancelled"})),
            _ if cancelled => Ok(json!({"stopReason": "cancelled"})),
            "failed" => {
                let e = turn.get("error").unwrap_or(&Value::Null);
                Err(turn_error(e))
            }
            _ => Ok(json!({"stopReason": "end_turn"})),
        };
        let _ = tx.send(answer);
    }

    // ---- Items ----

    /// Text of a message or thought; a new message (another key) starts a paragraph.
    fn text(&self, kind: &'static str, key: &str, text: &str) {
        if text.is_empty() {
            return;
        }
        let gap = {
            let mut st = self.st.lock();
            let gap = st.last_text.as_ref().is_some_and(|(k, i)| *k == kind && i != key);
            st.last_text = Some((kind, key.into()));
            gap
        };
        let text = if gap { format!("\n\n{text}") } else { text.to_string() };
        self.update(json!({"sessionUpdate": kind, "content": {"type": "text", "text": text}}));
    }

    fn delta(&self, kind: &'static str, params: &Value, part: Option<u64>) {
        let item = str_of(params, "itemId");
        self.st.lock().streamed.insert(item.into());
        let key = part.map(|p| format!("{item}#{p}")).unwrap_or_else(|| item.into());
        self.text(kind, &key, str_of(params, "delta"));
    }

    /// An item of the conversation started or completed; `replay`: from an earlier session.
    fn item(&self, item: &Value, done: bool, replay: bool) {
        let id = str_of(item, "id");
        let streamed = self.st.lock().streamed.contains(id);
        match str_of(item, "type") {
            "userMessage" if replay => {
                let text: Vec<&str> = list(item, "/content").map(|c| str_of(c, "text")).filter(|t| !t.is_empty()).collect();
                self.text("user_message_chunk", id, &text.join("\n\n"));
            }
            "agentMessage" | "plan" if done && !streamed => self.text("agent_message_chunk", id, str_of(item, "text")),
            "reasoning" if done && !streamed => {
                let parts: Vec<&str> = list(item, "/summary").filter_map(Value::as_str).collect();
                self.text("agent_thought_chunk", id, &parts.join("\n\n"));
            }
            _ => {
                if str_of(item, "type") == "fileChange" {
                    self.st.lock().changes.insert(id.into(), item.clone());
                }
                let live = if done { self.st.lock().live.remove(id).map(|(o, _)| o) } else { None };
                let Some(mut call) = tool_call(item, live.as_deref()) else { return };
                {
                    let mut st = self.st.lock();
                    st.last_text = None;
                    if !replay && call["status"] == "in_progress" {
                        st.running.insert(id.into());
                    } else {
                        st.running.remove(id);
                    }
                }
                call["sessionUpdate"] = if done && !replay { "tool_call_update" } else { "tool_call" }.into();
                // Left open in an interrupted turn: nothing is running any more.
                if replay && call["status"] == "in_progress" {
                    call["status"] = "failed".into();
                }
                self.update(call);
            }
        }
    }

    /// Output of a running command, passed on a few times a second.
    fn output(&self, params: &Value) {
        let id = str_of(params, "itemId");
        let text = {
            let mut st = self.st.lock();
            let now = Instant::now();
            let (out, sent) = st
                .live
                .entry(id.into())
                .or_insert_with(|| (String::new(), now.checked_sub(LIVE_EVERY).unwrap_or(now)));
            if out.len() < MAX_LIVE {
                out.push_str(str_of(params, "delta"));
            }
            if now.duration_since(*sent) < LIVE_EVERY {
                return;
            }
            *sent = now;
            out.clone()
        };
        self.update(json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "content": [text_block(&text)]}));
    }

    fn on_notification(&self, method: &str, p: &Value) {
        // Subagents have threads of their own: they stay out of the conversation.
        let thread = p.get("threadId").and_then(Value::as_str);
        if thread.is_some_and(|t| t != self.st.lock().thread) {
            return;
        }
        match method {
            "turn/started" => {
                let cancelled = {
                    let mut st = self.st.lock();
                    st.turn_id = p.pointer("/turn/id").and_then(Value::as_str).map(String::from);
                    st.cancelled
                };
                if cancelled {
                    self.interrupt();
                }
            }
            "turn/completed" => self.turn_completed(p.get("turn").unwrap_or(&Value::Null)),
            "turn/plan/updated" => {
                let entries: Vec<Value> = list(p, "/plan")
                    .map(|e| {
                        let status = if str_of(e, "status") == "inProgress" { "in_progress" } else { str_of(e, "status") };
                        json!({"content": str_of(e, "step"), "status": status, "priority": "medium"})
                    })
                    .collect();
                self.st.lock().last_text = None;
                self.update(json!({"sessionUpdate": "plan", "entries": entries}));
            }
            "item/started" => self.item(p.get("item").unwrap_or(&Value::Null), false, false),
            "item/completed" => self.item(p.get("item").unwrap_or(&Value::Null), true, false),
            "item/agentMessage/delta" | "item/plan/delta" => self.delta("agent_message_chunk", p, None),
            "item/reasoning/summaryTextDelta" => {
                self.delta("agent_thought_chunk", p, p.get("summaryIndex").and_then(Value::as_u64))
            }
            "item/commandExecution/outputDelta" => self.output(p),
            "item/fileChange/patchUpdated" => {
                let item = json!({"type": "fileChange", "id": str_of(p, "itemId"), "changes": p.get("changes"), "status": "inProgress"});
                self.item(&item, false, false);
            }
            "thread/tokenUsage/updated" => {
                let used = p.pointer("/tokenUsage/last/totalTokens").and_then(Value::as_u64);
                let size = p.pointer("/tokenUsage/modelContextWindow").and_then(Value::as_u64);
                if let (Some(used), Some(size)) = (used, size) {
                    self.update(json!({"sessionUpdate": "usage_update", "used": used, "size": size}));
                }
            }
            "thread/name/updated" => {
                if let Some(name) = p.get("threadName").and_then(Value::as_str) {
                    self.update(json!({"sessionUpdate": "session_info_update", "title": name}));
                }
            }
            _ => {}
        }
    }

    // ---- Requests from Codex ----

    fn ask(&self, request: Value, open: Open, method: &str, mut params: Value) {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        {
            let mut st = self.st.lock();
            params["sessionId"] = st.thread.clone().into();
            st.open.insert(n, (request, open));
        }
        (self.emit)(Incoming::Request { id: json!(n), method: method.into(), params });
    }

    fn on_request(&self, id: Value, method: &str, p: &Value) {
        let item = str_of(p, "itemId");
        let mode = self.st.lock().mode.clone();
        // Auto chosen while the turn runs: nono is the limit, so nothing is left to ask.
        let auto = mode == "auto" && self.sandboxed;
        let session = json!([
            {"optionId": "allow", "name": "Allow", "kind": "allow_once"},
            {"optionId": "always", "name": "Allow in this session", "kind": "allow_always"},
            {"optionId": "deny", "name": "Deny", "kind": "reject_once"},
        ]);
        match method {
            "item/commandExecution/requestApproval" => {
                let command = str_of(p, "command");
                if auto || is_journal(p) {
                    return self.answer(&id, json!({"decision": "accept"}));
                }
                let mut title = if command.is_empty() { str_of(p, "reason").to_string() } else { inner_command(command) };
                if let Some(host) = p.pointer("/networkApprovalContext/host").and_then(Value::as_str) {
                    title = format!("{host}\n{title}").trim().into();
                } else if !command.is_empty() && !str_of(p, "reason").is_empty() {
                    title = format!("{title}\n{}", str_of(p, "reason"));
                }
                let call = json!({"toolCallId": item, "title": title});
                self.ask_permission(id, Open::Decision, call, session);
            }
            "item/fileChange/requestApproval" => {
                let (change, cwd) = {
                    let st = self.st.lock();
                    (st.changes.get(item).cloned().unwrap_or(Value::Null), st.cwd.clone())
                };
                if auto || (mode == "accept-edits" && p.get("grantRoot").is_none_or(Value::is_null) && inside(&change, &cwd)) {
                    return self.answer(&id, json!({"decision": "accept"}));
                }
                let mut call = tool_call(&change, None).unwrap_or_else(|| json!({"title": "Edit files"}));
                call["toolCallId"] = item.into();
                self.ask_permission(id, Open::Decision, call, session);
            }
            "item/permissions/requestApproval" => {
                let wanted = p.get("permissions").cloned().unwrap_or(Value::Null);
                let title = match str_of(p, "reason") {
                    "" => "Codex asks for more permissions.".to_string(),
                    r => r.to_string(),
                };
                let detail = serde_json::to_string(&wanted).unwrap_or_default();
                let call = json!({"title": format!("{title}\n{detail}")});
                self.ask_permission(id, Open::Permissions(wanted), call, session);
            }
            "mcpServer/elicitation/request" => {
                let message = format!("{}: {}", str_of(p, "serverName"), str_of(p, "message"));
                let schema = p.get("requestedSchema").cloned().unwrap_or(Value::Null);
                let form = schema.get("properties").and_then(Value::as_object).is_some_and(|m| !m.is_empty());
                if str_of(p, "mode") == "url" {
                    self.answer(&id, json!({"action": "decline", "content": null, "_meta": null}));
                } else if form {
                    self.ask(id, Open::Elicitation { form }, "elicitation/create", json!({"message": message, "requestedSchema": schema}));
                } else {
                    let options = json!([
                        {"optionId": "allow", "name": "Allow", "kind": "allow_once"},
                        {"optionId": "deny", "name": "Deny", "kind": "reject_once"},
                    ]);
                    self.ask_permission(id, Open::Elicitation { form }, json!({"title": message}), options);
                }
            }
            "item/tool/requestUserInput" => {
                let questions: Vec<&Value> = list(p, "/questions").collect();
                // Answers stay in the conversation: no place for a secret.
                if questions.iter().any(|q| q.get("isSecret").and_then(Value::as_bool) == Some(true)) {
                    return self.answer(&id, json!({"answers": {}}));
                }
                let (schema, message) = question_form(&questions);
                let ids = questions.iter().map(|q| str_of(q, "id").to_string()).collect();
                self.ask(id, Open::Input(ids), "elicitation/create", json!({"message": message, "requestedSchema": schema}));
            }
            _ => {
                let _ = self.write(&json!({"id": id, "error": {"code": -32601, "message": "Not supported by HIDE."}}));
            }
        }
    }

    fn ask_permission(&self, id: Value, open: Open, call: Value, options: Value) {
        self.ask(id, open, "session/request_permission", json!({"toolCall": call, "options": options}));
    }

    fn answer(&self, id: &Value, result: Value) {
        let _ = self.write(&json!({"id": id, "result": result}));
    }
}

impl Adapter for Bridge {
    fn request(&self, method: &str, params: Value) -> Answer {
        match method {
            "initialize" => {
                let client = params.get("clientInfo").cloned().unwrap_or_else(|| json!({"name": "hearthidea", "version": "0"}));
                let init = self.call(
                    "initialize",
                    json!({"clientInfo": client, "capabilities": {"experimentalApi": false, "requestAttestation": false}}),
                    Duration::from_secs(60),
                )?;
                self.write(&json!({"method": "initialized"}))?;
                // "<client>/<codex version> (…)".
                let version = str_of(&init, "userAgent")
                    .split_once('/')
                    .and_then(|(_, r)| r.split_whitespace().next())
                    .unwrap_or("");
                Ok(json!({
                    "protocolVersion": 1,
                    "agentCapabilities": {"loadSession": true, "promptCapabilities": {"image": true}},
                    "agentInfo": {"name": "Codex", "version": version},
                    "_meta": {"steering": {"supported": true}},
                }))
            }
            "session/new" | "session/load" => self.open_thread(&params),
            "session/prompt" => self.prompt(&params),
            "_session/steering" => self.steer(&params),
            "session/set_config_option" => self.set_option(str_of(&params, "configId"), str_of(&params, "value")),
            _ => Err(RpcError { code: -32601, message: format!("{method} is not supported by Codex.") }),
        }
    }

    fn notify(&self, method: &str, _params: Value) {
        if method == "session/cancel" {
            {
                let mut st = self.st.lock();
                st.cancelled = st.turn.is_some();
            }
            self.interrupt();
        }
    }

    /// Hearth's answer to an approval or question it was asked.
    fn respond(&self, id: &Value, result: Value) {
        let Some((request, open)) = id.as_u64().and_then(|n| self.st.lock().open.remove(&n)) else { return };
        let option = result.pointer("/outcome/optionId").and_then(Value::as_str).unwrap_or("");
        let cancelled = result.pointer("/outcome/outcome").and_then(Value::as_str) == Some("cancelled");
        let content = result.get("content").cloned().unwrap_or_else(|| json!({}));
        let answer = match open {
            Open::Decision => json!({"decision": match option {
                "allow" => "accept",
                "always" => "acceptForSession",
                _ if cancelled => "cancel",
                _ => "decline",
            }}),
            Open::Permissions(wanted) => {
                let granted: Map<String, Value> = match option {
                    "allow" | "always" => wanted.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect(),
                    _ => Map::new(),
                };
                json!({"permissions": granted, "scope": if option == "always" { "session" } else { "turn" }})
            }
            Open::Elicitation { form } => {
                let action = match () {
                    _ if form => str_of(&result, "action"),
                    _ if option == "allow" => "accept",
                    _ if cancelled => "cancel",
                    _ => "decline",
                };
                let content = if action == "accept" { content } else { Value::Null };
                json!({"action": action, "content": content, "_meta": null})
            }
            Open::Input(ids) => {
                let mut answers = Map::new();
                for q in ids {
                    let given: Vec<&str> = [q.clone(), other_key(&q)]
                        .iter()
                        .filter_map(|k| content.get(k).and_then(Value::as_str))
                        .filter(|a| !a.is_empty())
                        .collect();
                    if !given.is_empty() {
                        answers.insert(q, json!({"answers": given}));
                    }
                }
                json!({"answers": answers})
            }
        };
        self.answer(&request, answer);
    }

    fn respond_error(&self, id: &Value, code: i64, message: &str) {
        let Some((request, _)) = id.as_u64().and_then(|n| self.st.lock().open.remove(&n)) else { return };
        let _ = self.write(&json!({"id": request, "error": {"code": code, "message": message}}));
    }

    fn on_message(&self, msg: Value) {
        let method = msg.get("method").and_then(Value::as_str);
        let params = msg.get("params").unwrap_or(&Value::Null);
        match (method, msg.get("id")) {
            (Some(m), Some(id)) => self.on_request(id.clone(), m, params),
            (Some(m), None) => self.on_notification(m, params),
            (None, Some(id)) => {
                let Some(tx) = id.as_u64().and_then(|n| self.st.lock().pending.remove(&n)) else { return };
                let _ = tx.send(match msg.get("error") {
                    Some(e) => Err(RpcError {
                        code: e.get("code").and_then(Value::as_i64).unwrap_or(-32603),
                        message: str_of(e, "message").into(),
                    }),
                    None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                });
            }
            _ => {}
        }
    }

    /// Codex' output closed: every waiting call fails.
    fn ended(&self) {
        let mut st = self.st.lock();
        st.ended = true;
        let waiting: Vec<_> = st.pending.drain().map(|(_, tx)| tx).collect();
        for tx in waiting.into_iter().chain(st.turn.take()) {
            let _ = tx.send(Err(local("The agent has ended.")));
        }
    }
}

fn local(message: impl Into<String>) -> RpcError {
    RpcError { code: -32603, message: message.into() }
}

fn auth(message: impl Into<String>) -> RpcError {
    RpcError { code: -32000, message: message.into() }
}

fn turn_error(e: &Value) -> RpcError {
    let text = match str_of(e, "message") {
        "" => "Codex could not finish the turn.".to_string(),
        // The API's answer as it came: show its message.
        m => serde_json::from_str::<Value>(m)
            .ok()
            .and_then(|v| v.pointer("/error/message").or_else(|| v.get("message")).and_then(Value::as_str).map(String::from))
            .unwrap_or_else(|| m.to_string()),
    };
    if e.get("codexErrorInfo").and_then(Value::as_str) == Some("unauthorized") {
        auth(text)
    } else {
        local(text)
    }
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn list<'a>(v: &'a Value, pointer: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    v.pointer(pointer).and_then(Value::as_array).into_iter().flatten()
}

fn input(params: &Value) -> Value {
    let mut out: Vec<Value> = list(params, "/prompt")
        .filter(|b| str_of(b, "type") == "image")
        .map(|b| json!({"type": "image", "url": format!("data:{};base64,{}", str_of(b, "mimeType"), str_of(b, "data"))}))
        .collect();
    let text = prompt_text(params);
    if !text.is_empty() || out.is_empty() {
        out.push(json!({"type": "text", "text": text, "text_elements": []}));
    }
    out.into()
}

fn text_block(text: &str) -> Value {
    json!({"type": "content", "content": {"type": "text", "text": text}})
}

fn prompt_text(params: &Value) -> String {
    list(params, "/prompt").map(|b| str_of(b, "text")).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n")
}

fn efforts_of<'a>(models: &'a [Value], model: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    let found = models.iter().find(|m| str_of(m, "model") == model);
    found.into_iter().flat_map(|m| list(m, "/supportedReasoningEfforts"))
}

fn default_effort(models: &[Value], model: &str) -> String {
    models.iter().find(|m| str_of(m, "model") == model).map(|m| str_of(m, "defaultReasoningEffort").to_string()).unwrap_or_default()
}

fn title_case(s: &str) -> String {
    if s == "xhigh" {
        return "Extra high".into();
    }
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn short(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or("").trim();
    if line.chars().count() > MAX_TITLE {
        format!("{}…", line.chars().take(MAX_TITLE).collect::<String>())
    } else {
        line.to_string()
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The script of `/bin/zsh -lc '…'`, as Codex runs its commands; anything else unchanged.
fn inner_command(command: &str) -> String {
    let Some((shell, script)) = command.split_once(" -lc ").or_else(|| command.split_once(" -c ")) else {
        return command.into();
    };
    if shell.contains(' ') || !shell.ends_with("sh") {
        return command.into();
    }
    let s = script.trim();
    if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        s[1..s.len() - 1].replace("'\\''", "'").replace("'\"'\"'", "'")
    } else if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s[1..s.len() - 1].replace("\\\"", "\"").replace("\\$", "$").replace("\\`", "`").replace("\\\\", "\\")
    } else {
        s.into()
    }
}

/// A plain call of Hearth's own journal helper: nothing chained, substituted or redirected.
fn is_journal(p: &Value) -> bool {
    let command = str_of(p, "command");
    p.get("networkApprovalContext").is_none_or(Value::is_null)
        && inner_command(command).starts_with("hearth-journal ")
        && !command.contains([';', '&', '|', '<', '>', '$', '`', '(', ')', '{', '}', '\\', '\n', '\r'])
}

/// Whether every changed file (and move target) lies inside the project.
fn inside(change: &Value, cwd: &str) -> bool {
    let ok = |p: &str| {
        let path = Path::new(p);
        !p.is_empty()
            && !cwd.is_empty()
            && !path.components().any(|c| c == Component::ParentDir)
            // Relative means no root and no drive: on Windows `/x` and `C:x` are relative to
            // the current drive or its folder, not to the project.
            && ((!path.has_root() && !path.components().any(|c| matches!(c, Component::Prefix(_)))) || path.starts_with(cwd))
    };
    let mut changes = list(change, "/changes").peekable();
    changes.peek().is_some()
        && changes.all(|c| ok(str_of(c, "path")) && c.pointer("/kind/move_path").and_then(Value::as_str).is_none_or(ok))
}

/// An ACP tool call for a thread item (`None`: nothing to show).
fn tool_call(item: &Value, live: Option<&str>) -> Option<Value> {
    let status = match str_of(item, "status") {
        "inProgress" => "in_progress",
        "failed" | "declined" => "failed",
        _ => "completed",
    };
    let mut content: Option<Vec<Value>> = None;
    let mut locations: Vec<&str> = vec![];
    let (kind, title) = match str_of(item, "type") {
        "commandExecution" => {
            let out = item.get("aggregatedOutput").and_then(Value::as_str).or(live).unwrap_or("");
            if !out.is_empty() {
                content = Some(vec![text_block(out)]);
            }
            let command = short(&inner_command(str_of(item, "command")));
            let actions: Vec<&Value> = list(item, "/commandActions").collect();
            match actions.as_slice() {
                [a] if str_of(a, "type") == "read" => {
                    locations.push(str_of(a, "path"));
                    ("read", format!("Read {}", str_of(a, "name")))
                }
                [a] if str_of(a, "type") == "search" && !str_of(a, "query").is_empty() => {
                    ("search", format!("Search “{}”", short(str_of(a, "query"))))
                }
                _ => ("execute", command),
            }
        }
        "fileChange" => {
            let changes: Vec<&Value> = list(item, "/changes").collect();
            content = Some(changes.iter().flat_map(|c| diffs(c)).collect());
            locations = changes.iter().map(|c| str_of(c, "path")).collect();
            let title = match changes.as_slice() {
                [c] => {
                    let verb = match c.pointer("/kind/type").and_then(Value::as_str) {
                        Some("add") => "Write",
                        Some("delete") => "Delete",
                        _ => "Edit",
                    };
                    format!("{verb} {}", file_name(str_of(c, "path")))
                }
                c => format!("Edit {} files", c.len()),
            };
            ("edit", title)
        }
        "mcpToolCall" => {
            let text: Vec<&str> = list(item, "/result/content")
                .map(|c| str_of(c, "text"))
                .chain(item.pointer("/error/message").and_then(Value::as_str))
                .filter(|t| !t.is_empty())
                .collect();
            if !text.is_empty() {
                content = Some(vec![text_block(&text.join("\n"))]);
            }
            ("other", format!("{}: {}", str_of(item, "server"), str_of(item, "tool")))
        }
        "webSearch" => ("fetch", format!("Search the web: {}", short(str_of(item, "query")))),
        "imageView" => {
            locations.push(str_of(item, "path"));
            ("read", format!("Read {}", file_name(str_of(item, "path"))))
        }
        "collabAgentToolCall" => ("think", Some(short(str_of(item, "prompt"))).filter(|p| !p.is_empty()).unwrap_or_else(|| "Subagent".into())),
        "contextCompaction" => ("think", "Conversation summarized".into()),
        _ => return None,
    };
    let mut call = json!({"toolCallId": str_of(item, "id"), "title": title, "kind": kind, "status": status});
    locations.retain(|l| !l.is_empty());
    if !locations.is_empty() {
        call["locations"] = locations.iter().map(|l| json!({"path": l})).collect();
    }
    if let Some(c) = content {
        call["content"] = Value::Array(c);
    }
    Some(call)
}

/// A file change as ACP diffs. New and deleted files carry their content, edits a unified
/// diff: one ACP diff per hunk.
fn diffs(change: &Value) -> Vec<Value> {
    let path = str_of(change, "path");
    let text = str_of(change, "diff");
    let diff = |old: Value, new: &str| json!({"type": "diff", "path": path, "oldText": old, "newText": new});
    match change.pointer("/kind/type").and_then(Value::as_str) {
        Some("add") => return vec![diff(Value::Null, text)],
        Some("delete") => return vec![diff(text.into(), "")],
        _ => {}
    }
    let mut out = vec![];
    let mut hunk: Option<(Vec<&str>, Vec<&str>)> = None;
    let mut close = |h: Option<(Vec<&str>, Vec<&str>)>| {
        if let Some((old, new)) = h {
            out.push(diff(old.join("\n").into(), &new.join("\n")));
        }
    };
    for line in text.lines() {
        if line.starts_with("@@") {
            close(hunk.replace((vec![], vec![])));
            continue;
        }
        // Before the first hunk: file headers.
        let Some((old, new)) = hunk.as_mut() else { continue };
        match line.chars().next() {
            Some('-') => old.push(&line[1..]),
            Some('+') => new.push(&line[1..]),
            Some('\\') => {}
            _ => {
                let l = line.strip_prefix(' ').unwrap_or(line);
                old.push(l);
                new.push(l);
            }
        }
    }
    close(hunk);
    out
}

fn other_key(id: &str) -> String {
    format!("{id}__other")
}

/// Codex' questions as a form: a choice or text field per question, plus a text field where
/// another answer is allowed.
fn question_form(questions: &[&Value]) -> (Value, String) {
    let mut props = Map::new();
    let mut required: Vec<Value> = vec![];
    for q in questions {
        let id = str_of(q, "id");
        let title = match str_of(q, "header") {
            "" => str_of(q, "question"),
            h => h,
        };
        let choices: Vec<Value> = list(q, "/options")
            .map(|o| {
                let (l, d) = (str_of(o, "label"), str_of(o, "description"));
                json!({"const": l, "title": if d.is_empty() { l.to_string() } else { format!("{l} – {d}") }})
            })
            .collect();
        let mut field = json!({"type": "string", "title": title, "description": str_of(q, "question")});
        let other = !choices.is_empty() && q.get("isOther").and_then(Value::as_bool) == Some(true);
        if !choices.is_empty() {
            field["oneOf"] = Value::Array(choices);
        }
        props.insert(id.into(), field);
        if other {
            props.insert(other_key(id), json!({"type": "string", "title": "Other"}));
        } else {
            required.push(id.into());
        }
    }
    let message = match questions {
        [q] => str_of(q, "question").to_string(),
        _ => "Codex has some questions.".into(),
    };
    (json!({"type": "object", "properties": props, "required": required}), message)
}

#[cfg(test)]
#[path = "codex_app_tests.rs"]
mod tests;
