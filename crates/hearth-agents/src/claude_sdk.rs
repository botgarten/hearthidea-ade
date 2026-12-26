//! Claude Code as a chat session: Claude has no Agent Client Protocol, but its print mode
//! speaks the Agent SDK's stream-json protocol on stdin/stdout (`--input-format stream-json
//! --output-format stream-json --permission-prompt-tool stdio`). This bridge translates it to
//! the ACP calls and updates the rest of Hearth already understands (arguments:
//! `AgentKind::chat_arguments`), so a Claude chat behaves
//! like any ACP session: `acp::Connection` routes its requests here.
//!
//! The conversation is chosen on the command line (`--session-id` for a new one, `--resume`
//! to continue), so the bridge reports no `loadSession`; `session/new` answers with that ID.

use crate::acp::{Adapter, Emit, Incoming, RpcError, Writer};
use parking_lot::Mutex;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

const CONTROL_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_TITLE: usize = 160;

/// Permission modes offered in the chat (bypassing permissions stays a terminal option).
const MODES: [(&str, &str, &str); 4] = [
    ("default", "Ask", "Asks before edits and commands."),
    ("acceptEdits", "Accept edits", "Edits files without asking; asks before commands."),
    ("plan", "Plan", "Reads and plans; changes nothing until you approve the plan."),
    ("auto", "Auto", "Decides itself which actions need your approval."),
];

/// An approval or question Hearth shows, waiting for the person.
enum Open {
    Tool {
        request_id: String,
        input: Value,
        suggestions: Value,
        plan: bool,
    },
    Question {
        request_id: String,
        input: Value,
        /// Form field → (question text, option label for a multiple-choice checkbox).
        fields: Vec<(String, String, Option<String>)>,
    },
}

#[derive(Default)]
struct State {
    init: Option<Value>,
    model: String,
    effort: String,
    mode: String,
    control: HashMap<String, mpsc::Sender<Result<Value, RpcError>>>,
    turn: Option<mpsc::Sender<Result<Value, RpcError>>>,
    cancelled: bool,
    open: HashMap<u64, Open>,
    /// Assistant messages whose text arrived as stream events (the full message repeats it).
    streamed: HashSet<String>,
    /// Tool calls by ID: name and input (for the result update and diffs).
    tools: HashMap<String, (String, Value)>,
    /// Text Claude wrote itself (model `<synthetic>`), usually an error the result repeats.
    synthetic: Vec<String>,
    ended: bool,
}

pub struct Bridge {
    w: Writer,
    emit: Emit,
    session_id: String,
    next: AtomicU64,
    st: Mutex<State>,
    me: std::sync::Weak<Bridge>,
}

impl Bridge {
    /// `arguments` are the agent's command line: the session, model and effort are read from it.
    pub fn new(w: Writer, emit: Emit, arguments: &[String]) -> Arc<Self> {
        let flag = |name: &str| {
            arguments
                .iter()
                .position(|a| a == name)
                .and_then(|i| arguments.get(i + 1))
                .cloned()
        };
        let session_id = flag("--session-id")
            .or_else(|| flag("--resume"))
            .unwrap_or_default();
        Arc::new_cyclic(|me| Bridge {
            w,
            emit,
            session_id,
            next: AtomicU64::new(1),
            st: Mutex::new(State {
                model: flag("--model").unwrap_or_else(|| "default".into()),
                effort: flag("--effort").unwrap_or_default(),
                mode: "default".into(),
                ..Default::default()
            }),
            me: me.clone(),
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
        (self.emit)(Incoming::Notification {
            method: "session/update".into(),
            params: json!({"sessionId": self.session_id, "update": update}),
        });
    }

    /// Sends a control request to Claude and waits for its answer.
    fn control(&self, request: Value, timeout: Duration) -> Result<Value, RpcError> {
        let id = format!("hearth-{}", self.next.fetch_add(1, Ordering::Relaxed));
        let (tx, rx) = mpsc::channel();
        {
            let mut st = self.st.lock();
            if st.ended {
                return Err(local("The agent has ended."));
            }
            st.control.insert(id.clone(), tx);
        }
        let sent = self.write(&json!({"type": "control_request", "request_id": id, "request": request}));
        if let Err(e) = sent {
            self.st.lock().control.remove(&id);
            return Err(e);
        }
        let answer = rx
            .recv_timeout(timeout)
            .map_err(|_| local("Claude Code did not answer in time."));
        self.st.lock().control.remove(&id);
        answer?
    }

}

impl Adapter for Bridge {
    // ---- ACP requests from Hearth ----

    fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        match method {
            "initialize" => {
                let init = self.control(json!({"subtype": "initialize"}), Duration::from_secs(90))?;
                let version = init
                    .get("claude_code_version")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if let Some(m) = init.get("current_permission_mode").and_then(Value::as_str) {
                    self.st.lock().mode = m.into();
                }
                self.st.lock().init = Some(init);
                Ok(json!({
                    "protocolVersion": 1,
                    "agentCapabilities": {"loadSession": false, "promptCapabilities": {"image": true}},
                    "agentInfo": {"name": "Claude Code", "version": version},
                }))
            }
            "session/new" | "session/load" => {
                if self.session_id.is_empty() {
                    return Err(local("No session ID on the command line."));
                }
                if let Ok(s) = self.control(json!({"subtype": "get_settings"}), CONTROL_TIMEOUT) {
                    if let Some(e) = s.pointer("/applied/effort").and_then(Value::as_str) {
                        self.st.lock().effort = e.into();
                    }
                }
                let commands = self.commands();
                self.update(json!({"sessionUpdate": "available_commands_update", "availableCommands": commands}));
                self.refresh_usage();
                Ok(json!({"sessionId": self.session_id, "configOptions": self.options()}))
            }
            "session/prompt" => {
                let content = prompt_content(&params);
                let (tx, rx) = mpsc::channel();
                {
                    let mut st = self.st.lock();
                    if st.ended {
                        return Err(local("The agent has ended."));
                    }
                    st.cancelled = false;
                    st.turn = Some(tx);
                }
                self.write(&json!({
                    "type": "user",
                    "message": {"role": "user", "content": content},
                    "parent_tool_use_id": null,
                    "session_id": self.session_id,
                }))?;
                rx.recv().map_err(|_| local("The agent has ended."))?
            }
            "session/set_config_option" => {
                let option = params.get("configId").and_then(Value::as_str).unwrap_or("");
                let value = params.get("value").and_then(Value::as_str).unwrap_or("").to_string();
                match option {
                    "mode" => {
                        self.control(json!({"subtype": "set_permission_mode", "mode": value}), CONTROL_TIMEOUT)?;
                        self.st.lock().mode = value;
                    }
                    "model" => {
                        let req = if value == "default" {
                            json!({"subtype": "set_model"})
                        } else {
                            json!({"subtype": "set_model", "model": value})
                        };
                        self.control(req, CONTROL_TIMEOUT)?;
                        let mut st = self.st.lock();
                        st.model = value;
                        // Keep the effort only when the new model offers it.
                        let levels = levels_of(st.init.as_ref(), &st.model);
                        if !levels.iter().any(|l| *l == st.effort) {
                            st.effort = String::new();
                        }
                    }
                    "effort" => {
                        self.control(
                            json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": value}}),
                            CONTROL_TIMEOUT,
                        )?;
                        self.st.lock().effort = value;
                    }
                    _ => return Err(RpcError { code: -32602, message: "Unknown setting.".into() }),
                }
                Ok(json!({"configOptions": self.options()}))
            }
            _ => Err(RpcError { code: -32601, message: format!("{method} is not supported by Claude Code.") }),
        }
    }

    fn notify(&self, method: &str, _params: Value) {
        if method == "session/cancel" {
            self.st.lock().cancelled = true;
            let id = format!("hearth-{}", self.next.fetch_add(1, Ordering::Relaxed));
            let _ = self.write(&json!({"type": "control_request", "request_id": id, "request": {"subtype": "interrupt"}}));
        }
    }

    /// Hearth's answer to an approval or question it was asked.
    fn respond(&self, id: &Value, result: Value) {
        let Some(n) = id.as_u64() else { return };
        let Some(open) = self.st.lock().open.remove(&n) else { return };
        let (request_id, decision) = match open {
            Open::Tool { request_id, input, suggestions, plan } => {
                let option = result.pointer("/outcome/optionId").and_then(Value::as_str).unwrap_or("");
                let decision = match option {
                    "allow" => json!({"behavior": "allow", "updatedInput": input}),
                    "always" => json!({"behavior": "allow", "updatedInput": input, "updatedPermissions": suggestions}),
                    "accept-edits" if plan => json!({
                        "behavior": "allow",
                        "updatedInput": input,
                        "updatedPermissions": [{"type": "setMode", "mode": "acceptEdits", "destination": "session"}],
                    }),
                    "ask" if plan => json!({
                        "behavior": "allow",
                        "updatedInput": input,
                        "updatedPermissions": [{"type": "setMode", "mode": "default", "destination": "session"}],
                    }),
                    _ if plan => json!({"behavior": "deny", "message": "The user wants to keep planning. Ask what to change."}),
                    _ => json!({"behavior": "deny", "message": "The user denied this action."}),
                };
                (request_id, decision)
            }
            Open::Question { request_id, input, fields } => {
                let decision = if result.get("action").and_then(Value::as_str) == Some("accept") {
                    let content = result.get("content").cloned().unwrap_or(Value::Null);
                    let mut answers: Map<String, Value> = Map::new();
                    for (field, question, label) in &fields {
                        let v = content.get(field);
                        match label {
                            Some(l) if v.and_then(Value::as_bool) == Some(true) => {
                                let e = answers.entry(question.clone()).or_insert_with(|| Value::String(String::new()));
                                let joined = match e.as_str() {
                                    Some("") | None => l.clone(),
                                    Some(prev) => format!("{prev}, {l}"),
                                };
                                *e = Value::String(joined);
                            }
                            None => {
                                if let Some(s) = v.and_then(Value::as_str).filter(|s| !s.is_empty()) {
                                    answers.insert(question.clone(), Value::String(s.into()));
                                }
                            }
                            _ => {}
                        }
                    }
                    let mut updated = input.clone();
                    updated["answers"] = Value::Object(answers);
                    json!({"behavior": "allow", "updatedInput": updated})
                } else {
                    json!({"behavior": "deny", "message": "The user did not answer the question."})
                };
                (request_id, decision)
            }
        };
        let _ = self.write(&json!({
            "type": "control_response",
            "response": {"subtype": "success", "request_id": request_id, "response": decision},
        }));
    }

    fn respond_error(&self, id: &Value, _code: i64, message: &str) {
        let Some(n) = id.as_u64() else { return };
        let Some(open) = self.st.lock().open.remove(&n) else { return };
        let request_id = match open {
            Open::Tool { request_id, .. } | Open::Question { request_id, .. } => request_id,
        };
        let _ = self.write(&json!({
            "type": "control_response",
            "response": {"subtype": "error", "request_id": request_id, "error": message},
        }));
    }

    /// Claude's output closed: every waiting call fails.
    fn ended(&self) {
        let mut st = self.st.lock();
        st.ended = true;
        for (_, tx) in st.control.drain() {
            let _ = tx.send(Err(local("The agent has ended.")));
        }
        if let Some(tx) = st.turn.take() {
            let _ = tx.send(Err(local("The agent has ended.")));
        }
    }

    fn on_message(&self, msg: Value) {
        self.message(msg);
    }
}

impl Bridge {
    // ---- Settings ----

    fn options(&self) -> Vec<Value> {
        let st = self.st.lock();
        let models: Vec<Value> = st
            .init
            .as_ref()
            .and_then(|i| i.get("models"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let value = m.get("value").and_then(Value::as_str)?;
                Some(json!({
                    "value": value,
                    "name": m.get("displayName").and_then(Value::as_str).unwrap_or(value),
                    "description": m.get("description"),
                }))
            })
            .collect();
        let auto = st
            .init
            .as_ref()
            .and_then(|i| model_info(i, &st.model))
            .and_then(|m| m.get("supportsAutoMode"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let modes: Vec<Value> = MODES
            .iter()
            .filter(|(id, ..)| *id != "auto" || auto || st.mode == "auto")
            .map(|(id, name, desc)| json!({"value": id, "name": name, "description": desc}))
            .collect();
        let mut out = vec![json!({
            "id": "mode", "name": "Mode", "category": "mode", "type": "select",
            "currentValue": st.mode, "options": modes,
        })];
        if !models.is_empty() {
            out.push(json!({
                "id": "model", "name": "Model", "category": "model", "type": "select",
                "currentValue": st.model, "options": models,
            }));
        }
        let levels = levels_of(st.init.as_ref(), &st.model);
        if !levels.is_empty() {
            let choices: Vec<Value> = levels.iter().map(|l| json!({"value": l, "name": title_case(l)})).collect();
            out.push(json!({
                "id": "effort", "name": "Effort", "category": "thought_level", "type": "select",
                "currentValue": st.effort, "options": choices,
            }));
        }
        out
    }

    fn commands(&self) -> Vec<Value> {
        let st = self.st.lock();
        st.init
            .as_ref()
            .and_then(|i| i.get("commands"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|c| {
                let name = c.get("name").and_then(Value::as_str)?;
                let mut cmd = json!({"name": name, "description": c.get("description").and_then(Value::as_str).unwrap_or("")});
                if let Some(h) = c.get("argumentHint").and_then(Value::as_str).filter(|h| !h.is_empty()) {
                    cmd["input"] = json!({"hint": h});
                }
                Some(cmd)
            })
            .collect()
    }

    /// Asks for the context window use in the background (never on the reader thread: the
    /// answer arrives there).
    fn refresh_usage(&self) {
        let Some(me) = self.me.upgrade() else { return };
        std::thread::Builder::new()
            .name("claude-usage".into())
            .spawn(move || {
                if let Ok(u) = me.control(json!({"subtype": "get_context_usage"}), CONTROL_TIMEOUT) {
                    let used = u.get("totalTokens").and_then(Value::as_u64);
                    let size = u.get("maxTokens").and_then(Value::as_u64);
                    if let (Some(used), Some(size)) = (used, size) {
                        me.update(json!({"sessionUpdate": "usage_update", "used": used, "size": size}));
                    }
                }
            })
            .ok();
    }

    // ---- Messages from Claude ----

    fn message(&self, msg: Value) {
        let kind = msg.get("type").and_then(Value::as_str).unwrap_or("");
        // Subagents work inside a tool call: their own messages stay out of the conversation.
        let nested = msg.get("parent_tool_use_id").is_some_and(|p| !p.is_null());
        match kind {
            "control_response" => {
                let r = msg.get("response").cloned().unwrap_or(Value::Null);
                let id = r.get("request_id").and_then(Value::as_str).unwrap_or("");
                let Some(tx) = self.st.lock().control.remove(id) else { return };
                let answer = if r.get("subtype").and_then(Value::as_str) == Some("error") {
                    Err(local(r.get("error").and_then(Value::as_str).unwrap_or("Claude Code refused the request.")))
                } else {
                    Ok(r.get("response").cloned().unwrap_or(Value::Null))
                };
                let _ = tx.send(answer);
            }
            "control_request" => self.on_control(&msg),
            "control_cancel_request" => {
                let id = msg.get("request_id").and_then(Value::as_str).unwrap_or("");
                self.st.lock().open.retain(|_, o| match o {
                    Open::Tool { request_id, .. } | Open::Question { request_id, .. } => request_id != id,
                });
            }
            "stream_event" if !nested => self.on_stream(msg.get("event").unwrap_or(&Value::Null)),
            "assistant" if !nested => self.on_assistant(&msg),
            "user" if !nested => self.on_tool_results(&msg),
            "system" => {
                if let Some(mode) = msg.get("permissionMode").and_then(Value::as_str) {
                    let changed = {
                        let mut st = self.st.lock();
                        let changed = st.mode != mode;
                        st.mode = mode.into();
                        changed
                    };
                    if changed {
                        self.update(json!({"sessionUpdate": "current_mode_update", "currentModeId": mode}));
                    }
                }
                if msg.get("subtype").and_then(Value::as_str) == Some("init") {
                    if let Some(m) = msg.get("model").and_then(Value::as_str) {
                        // The resolved name (claude-…): show the choice it belongs to.
                        let mut st = self.st.lock();
                        let current = st.init.as_ref().and_then(|i| model_info(i, &st.model)).and_then(|i| {
                            i.get("resolvedModel").and_then(Value::as_str).map(String::from)
                        });
                        if current.as_deref() != Some(m) {
                            if let Some(v) = st.init.as_ref().and_then(|i| choice_for(i, m)) {
                                st.model = v;
                            }
                        }
                    }
                }
            }
            "result" => self.on_result(&msg),
            _ => {}
        }
    }

    fn on_stream(&self, e: &Value) {
        match e.get("type").and_then(Value::as_str) {
            Some("message_start") => {
                if let Some(id) = e.pointer("/message/id").and_then(Value::as_str) {
                    self.st.lock().streamed.insert(id.into());
                }
            }
            Some("content_block_delta") => {
                let d = e.get("delta").unwrap_or(&Value::Null);
                let (kind, text) = match d.get("type").and_then(Value::as_str) {
                    Some("text_delta") => ("agent_message_chunk", d.get("text")),
                    Some("thinking_delta") => ("agent_thought_chunk", d.get("thinking")),
                    _ => return,
                };
                if let Some(t) = text.and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    self.update(json!({"sessionUpdate": kind, "content": {"type": "text", "text": t}}));
                }
            }
            _ => {}
        }
    }

    fn on_assistant(&self, msg: &Value) {
        if msg.pointer("/message/model").and_then(Value::as_str) == Some("<synthetic>") {
            let text = result_text(msg.pointer("/message/content"));
            if !text.trim().is_empty() {
                self.st.lock().synthetic.push(text);
            }
            return;
        }
        let streamed = msg
            .pointer("/message/id")
            .and_then(Value::as_str)
            .is_some_and(|id| self.st.lock().streamed.contains(id));
        for block in msg.pointer("/message/content").and_then(Value::as_array).into_iter().flatten() {
            match block.get("type").and_then(Value::as_str) {
                Some("text") if !streamed => {
                    if let Some(t) = block.get("text").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                        self.update(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": t}}));
                    }
                }
                Some("thinking") if !streamed => {
                    if let Some(t) = block.get("thinking").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                        self.update(json!({"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": t}}));
                    }
                }
                Some("tool_use") => {
                    let id = block.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                    let name = block.get("name").and_then(Value::as_str).unwrap_or("Tool").to_string();
                    let input = block.get("input").cloned().unwrap_or(Value::Null);
                    self.st.lock().tools.insert(id.clone(), (name.clone(), input.clone()));
                    if let Some(entries) = todo_entries(&name, &input) {
                        self.update(json!({"sessionUpdate": "plan", "entries": entries}));
                        continue;
                    }
                    let mut call = tool_call(&id, &name, &input);
                    call["sessionUpdate"] = "tool_call".into();
                    call["status"] = "in_progress".into();
                    self.update(call);
                }
                _ => {}
            }
        }
    }

    fn on_tool_results(&self, msg: &Value) {
        for block in msg.pointer("/message/content").and_then(Value::as_array).into_iter().flatten() {
            if block.get("type").and_then(Value::as_str) != Some("tool_result") {
                continue;
            }
            let id = block.get("tool_use_id").and_then(Value::as_str).unwrap_or("");
            let Some((name, input)) = self.st.lock().tools.get(id).cloned() else { continue };
            if todo_entries(&name, &input).is_some() {
                continue;
            }
            let failed = block.get("is_error").and_then(Value::as_bool).unwrap_or(false);
            let text = result_text(block.get("content"));
            let mut content = diffs(&name, &input);
            // Edits show their diff; their output only when something went wrong.
            if content.is_empty() || failed {
                if !text.is_empty() {
                    content.push(json!({"type": "content", "content": {"type": "text", "text": text}}));
                }
            }
            self.update(json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": id,
                "status": if failed { "failed" } else { "completed" },
                "content": content,
            }));
        }
    }

    fn on_result(&self, msg: &Value) {
        let (tx, cancelled, synthetic) = {
            let mut st = self.st.lock();
            st.streamed.clear();
            (st.turn.take(), std::mem::take(&mut st.cancelled), std::mem::take(&mut st.synthetic).join("\n\n"))
        };
        self.refresh_usage();
        let subtype = msg.get("subtype").and_then(Value::as_str).unwrap_or("");
        let is_error = msg.get("is_error").and_then(Value::as_bool).unwrap_or(false)
            || subtype != "success"
            || msg.get("terminal_reason").and_then(Value::as_str) == Some("api_error");
        // Claude's own text (a local command's output, a notice) is part of the reply unless
        // the turn failed: then it is the error, shown once as such.
        if !is_error && !cancelled && !synthetic.is_empty() {
            self.update(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": synthetic}}));
        }
        let Some(tx) = tx else { return };
        let answer = if cancelled {
            Ok(json!({"stopReason": "cancelled"}))
        } else if subtype == "error_max_turns" {
            Ok(json!({"stopReason": "max_turn_requests"}))
        } else if is_error {
            let text = msg
                .get("result")
                .and_then(Value::as_str)
                .map(String::from)
                .or_else(|| {
                    msg.get("errors").and_then(Value::as_array).map(|e| {
                        e.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n")
                    })
                })
                .filter(|t| !t.trim().is_empty())
                .or_else(|| Some(synthetic.clone()).filter(|t| !t.trim().is_empty()))
                .unwrap_or_else(|| "Claude Code could not finish the turn.".into());
            Err(RpcError { code: if is_auth_text(&text) { -32000 } else { -32603 }, message: text })
        } else {
            let reason = match msg.get("stop_reason").and_then(Value::as_str) {
                Some("max_tokens") => "max_tokens",
                Some("refusal") => "refusal",
                _ => "end_turn",
            };
            Ok(json!({"stopReason": reason}))
        };
        let _ = tx.send(answer);
    }

    /// Claude asks before using a tool (or asks the person a question).
    fn on_control(&self, msg: &Value) {
        let request_id = msg.get("request_id").and_then(Value::as_str).unwrap_or("").to_string();
        let req = msg.get("request").cloned().unwrap_or(Value::Null);
        if req.get("subtype").and_then(Value::as_str) != Some("can_use_tool") {
            let _ = self.write(&json!({
                "type": "control_response",
                "response": {"subtype": "error", "request_id": request_id, "error": "Not supported by HIDE."},
            }));
            return;
        }
        let name = req.get("tool_name").and_then(Value::as_str).unwrap_or("Tool").to_string();
        let input = req.get("input").cloned().unwrap_or(Value::Null);
        let tool_id = req.get("tool_use_id").and_then(Value::as_str).unwrap_or("").to_string();
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        if name == "AskUserQuestion" {
            let (schema, fields, message) = question_form(&input);
            self.st.lock().open.insert(n, Open::Question { request_id, input, fields });
            (self.emit)(Incoming::Request {
                id: json!(n),
                method: "elicitation/create".into(),
                params: json!({"sessionId": self.session_id, "message": message, "requestedSchema": schema}),
            });
            return;
        }
        let plan = name == "ExitPlanMode";
        let suggestions = req.get("permission_suggestions").cloned().unwrap_or(Value::Null);
        let mut call = tool_call(&tool_id, &name, &input);
        if plan {
            call["title"] = "Start with this plan?".into();
            if let Some(p) = input.get("plan").and_then(Value::as_str) {
                call["content"] = json!([{"type": "content", "content": {"type": "text", "text": p}}]);
            }
        } else if let Some(d) = req
            .get("description")
            .and_then(Value::as_str)
            .filter(|d| !d.is_empty() && call["title"].as_str().is_none_or(str::is_empty))
        {
            call["title"] = d.into();
        }
        let options = if plan {
            json!([
                {"optionId": "accept-edits", "name": "Yes, and accept edits", "kind": "allow_always"},
                {"optionId": "ask", "name": "Yes, ask before edits", "kind": "allow_once"},
                {"optionId": "keep", "name": "No, keep planning", "kind": "reject_once"},
            ])
        } else {
            let mut o = vec![json!({"optionId": "allow", "name": "Allow", "kind": "allow_once"})];
            if suggestions.as_array().is_some_and(|s| !s.is_empty()) {
                o.push(json!({"optionId": "always", "name": always_label(&suggestions), "kind": "allow_always"}));
            }
            o.push(json!({"optionId": "deny", "name": "Deny", "kind": "reject_once"}));
            Value::Array(o)
        };
        self.st.lock().open.insert(n, Open::Tool { request_id, input, suggestions, plan });
        (self.emit)(Incoming::Request {
            id: json!(n),
            method: "session/request_permission".into(),
            params: json!({"sessionId": self.session_id, "toolCall": call, "options": options}),
        });
    }
}

fn local(message: impl Into<String>) -> RpcError {
    RpcError { code: -32603, message: message.into() }
}

fn is_auth_text(text: &str) -> bool {
    let t = text.to_lowercase();
    t.contains("not logged in") || t.contains("/login") || t.contains("invalid api key") || t.contains("oauth token")
}

/// Plain text, or the API's content blocks when there are images.
fn prompt_content(params: &Value) -> Value {
    let text = prompt_text(params);
    let blocks = params.get("prompt").and_then(Value::as_array).into_iter().flatten();
    let mut content: Vec<Value> = blocks
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("image"))
        .map(|b| json!({"type": "image", "source": {"type": "base64", "media_type": b["mimeType"], "data": b["data"]}}))
        .collect();
    if content.is_empty() {
        return text.into();
    }
    if !text.is_empty() {
        content.push(json!({"type": "text", "text": text}));
    }
    content.into()
}

fn prompt_text(params: &Value) -> String {
    params
        .get("prompt")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| b.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn model_info<'a>(init: &'a Value, choice: &str) -> Option<&'a Value> {
    init.get("models")?
        .as_array()?
        .iter()
        .find(|m| m.get("value").and_then(Value::as_str) == Some(choice))
        .or_else(|| {
            init.get("models")?
                .as_array()?
                .iter()
                .find(|m| m.get("value").and_then(Value::as_str) == Some("default"))
        })
}

/// The model choice whose resolved name is `resolved` (the default one first).
fn choice_for(init: &Value, resolved: &str) -> Option<String> {
    let models = init.get("models")?.as_array()?;
    models
        .iter()
        .find(|m| m.get("resolvedModel").and_then(Value::as_str) == Some(resolved))
        .and_then(|m| m.get("value").and_then(Value::as_str))
        .map(String::from)
}

fn levels_of(init: Option<&Value>, model: &str) -> Vec<String> {
    init.and_then(|i| model_info(i, model))
        .filter(|m| m.get("supportsEffort").and_then(Value::as_bool).unwrap_or(false))
        .and_then(|m| m.get("supportedEffortLevels"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(String::from)
        .collect()
}

fn title_case(s: &str) -> String {
    match s {
        "xhigh" => "Extra high".into(),
        _ => {
            let mut c = s.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
    }
}

fn always_label(suggestions: &Value) -> String {
    let modes: Vec<&str> = suggestions
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s.get("type").and_then(Value::as_str) == Some("setMode"))
        .filter_map(|s| s.get("mode").and_then(Value::as_str))
        .collect();
    if modes.contains(&"acceptEdits") {
        "Allow all edits in this session".into()
    } else {
        "Always allow".into()
    }
}

fn str_of<'a>(input: &'a Value, key: &str) -> &'a str {
    input.get(key).and_then(Value::as_str).unwrap_or("")
}

fn short(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    if line.chars().count() > MAX_TITLE {
        format!("{}…", line.chars().take(MAX_TITLE).collect::<String>())
    } else {
        line.to_string()
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// An ACP tool call (title, kind, locations, diffs) for a Claude tool use.
fn tool_call(id: &str, name: &str, input: &Value) -> Value {
    let path = ["file_path", "notebook_path", "path"]
        .iter()
        .map(|k| str_of(input, k))
        .find(|p| !p.is_empty())
        .unwrap_or("");
    let (kind, title) = match name {
        "Read" => ("read", format!("Read {}", file_name(path))),
        "Write" => ("edit", format!("Write {}", file_name(path))),
        "Edit" | "MultiEdit" | "NotebookEdit" => ("edit", format!("Edit {}", file_name(path))),
        "Bash" => ("execute", short(str_of(input, "command"))),
        "Grep" => ("search", format!("Search “{}”", short(str_of(input, "pattern")))),
        "Glob" => ("search", format!("Find {}", short(str_of(input, "pattern")))),
        "WebFetch" => ("fetch", format!("Fetch {}", short(str_of(input, "url")))),
        "WebSearch" => ("fetch", format!("Search the web: {}", short(str_of(input, "query")))),
        "Task" | "Agent" => ("think", short(str_of(input, "description"))),
        "Skill" => ("other", format!("Skill {}", short(str_of(input, "skill")))),
        "ExitPlanMode" => ("think", "Plan".into()),
        _ => ("other", name.to_string()),
    };
    let title = if title.trim().is_empty() { name.to_string() } else { title };
    let mut call = json!({"toolCallId": id, "title": title, "kind": kind});
    if !path.is_empty() {
        call["locations"] = json!([{"path": path}]);
    }
    let d = diffs(name, input);
    if !d.is_empty() {
        call["content"] = Value::Array(d);
    }
    call
}

fn diffs(name: &str, input: &Value) -> Vec<Value> {
    let path = str_of(input, "file_path");
    match name {
        "Write" => vec![json!({"type": "diff", "path": path, "oldText": null, "newText": str_of(input, "content")})],
        "Edit" => vec![json!({
            "type": "diff", "path": path,
            "oldText": str_of(input, "old_string"), "newText": str_of(input, "new_string"),
        })],
        "MultiEdit" => input
            .get("edits")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|e| json!({
                "type": "diff", "path": path,
                "oldText": str_of(e, "old_string"), "newText": str_of(e, "new_string"),
            }))
            .collect(),
        _ => vec![],
    }
}

fn result_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Claude's to-do list (TodoWrite) is the turn's plan.
fn todo_entries(name: &str, input: &Value) -> Option<Vec<Value>> {
    if name != "TodoWrite" {
        return None;
    }
    Some(
        input
            .get("todos")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|t| json!({"content": str_of(t, "content"), "status": str_of(t, "status"), "priority": "medium"}))
            .collect(),
    )
}

/// AskUserQuestion as a form: one choice per question, a checkbox per option where several
/// may be picked. Returns the schema, the field mapping and the message.
fn question_form(input: &Value) -> (Value, Vec<(String, String, Option<String>)>, String) {
    let mut props = Map::new();
    let mut required = vec![];
    let mut fields = vec![];
    let questions: Vec<&Value> = input.get("questions").and_then(Value::as_array).into_iter().flatten().collect();
    for (qi, q) in questions.iter().enumerate() {
        let text = str_of(q, "question").to_string();
        let header = str_of(q, "header");
        let labels: Vec<(&str, &str)> = q
            .get("options")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|o| (str_of(o, "label"), str_of(o, "description")))
            .filter(|(l, _)| !l.is_empty())
            .collect();
        if q.get("multiSelect").and_then(Value::as_bool).unwrap_or(false) {
            for (oi, (label, desc)) in labels.iter().enumerate() {
                let key = format!("q{qi}_{oi}");
                let mut f = json!({"type": "boolean", "title": label, "default": false});
                let d = if oi == 0 { format!("{text}{}", if desc.is_empty() { String::new() } else { format!(" · {desc}") }) } else { desc.to_string() };
                if !d.is_empty() {
                    f["description"] = d.into();
                }
                props.insert(key.clone(), f);
                fields.push((key, text.clone(), Some(label.to_string())));
            }
        } else {
            let key = format!("q{qi}");
            let one_of: Vec<Value> = labels
                .iter()
                .map(|(l, d)| json!({"const": l, "title": if d.is_empty() { l.to_string() } else { format!("{l} – {d}") }}))
                .collect();
            props.insert(
                key.clone(),
                json!({"type": "string", "title": if header.is_empty() { text.clone() } else { header.to_string() }, "description": text, "oneOf": one_of}),
            );
            required.push(Value::String(key.clone()));
            fields.push((key, text.clone(), None));
        }
    }
    let message = match questions.as_slice() {
        [q] => str_of(q, "question").to_string(),
        _ => "Claude has some questions.".into(),
    };
    (json!({"type": "object", "properties": props, "required": required}), fields, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bridge(args: &[&str]) -> (Arc<Bridge>, mpsc::Receiver<Incoming>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let emit: Emit = Arc::new(move |m| {
            let _ = tx.lock().send(m);
        });
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        (Bridge::new(Arc::new(Mutex::new(None)), emit, &args), rx)
    }

    fn updates(rx: &mpsc::Receiver<Incoming>) -> Vec<Value> {
        rx.try_iter()
            .filter_map(|m| match m {
                Incoming::Notification { params, .. } => params.get("update").cloned(),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn reads_session_and_options_from_the_command_line() {
        let (b, _) = bridge(&["-p", "--session-id", "abc", "--model", "haiku", "--effort", "low"]);
        assert_eq!(b.session_id, "abc");
        assert_eq!(b.st.lock().model, "haiku");
        assert_eq!(b.st.lock().effort, "low");
        let (b, _) = bridge(&["--resume", "xyz"]);
        assert_eq!(b.session_id, "xyz");
        assert_eq!(b.st.lock().model, "default");
    }

    #[test]
    fn streamed_text_is_not_repeated() {
        let (b, rx) = bridge(&["--session-id", "s"]);
        b.on_message(json!({"type": "stream_event", "event": {"type": "message_start", "message": {"id": "m1"}}, "parent_tool_use_id": null}));
        b.on_message(json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "Hel"}}, "parent_tool_use_id": null}));
        b.on_message(json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "lo"}}, "parent_tool_use_id": null}));
        b.on_message(json!({"type": "assistant", "message": {"id": "m1", "content": [
            {"type": "text", "text": "Hello"},
            {"type": "tool_use", "id": "t1", "name": "Write", "input": {"file_path": "/p/a.txt", "content": "hi\n"}}
        ]}, "parent_tool_use_id": null}));
        // A subagent's messages stay out.
        b.on_message(json!({"type": "assistant", "message": {"id": "m2", "content": [{"type": "text", "text": "inner"}]}, "parent_tool_use_id": "t0"}));
        b.on_message(json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "File created"}]}, "parent_tool_use_id": null}));
        let u = updates(&rx);
        let text: String = u
            .iter()
            .filter(|u| u["sessionUpdate"] == "agent_message_chunk")
            .map(|u| u["content"]["text"].as_str().unwrap())
            .collect();
        assert_eq!(text, "Hello");
        let call = u.iter().find(|u| u["sessionUpdate"] == "tool_call").unwrap();
        assert_eq!(call["title"], "Write a.txt");
        assert_eq!(call["kind"], "edit");
        assert_eq!(call["content"][0]["newText"], "hi\n");
        let done = u.iter().find(|u| u["sessionUpdate"] == "tool_call_update").unwrap();
        assert_eq!(done["status"], "completed");
        // The diff stays; the success message is not shown for edits.
        assert_eq!(done["content"].as_array().unwrap().len(), 1);
        assert_eq!(done["content"][0]["type"], "diff");
    }

    #[test]
    fn permissions_become_acp_requests() {
        let (b, rx) = bridge(&["--session-id", "s"]);
        b.on_message(json!({"type": "control_request", "request_id": "r1", "request": {
            "subtype": "can_use_tool", "tool_name": "Bash", "input": {"command": "ls -la"},
            "permission_suggestions": [{"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "ls:*"}], "behavior": "allow", "destination": "localSettings"}],
            "tool_use_id": "t1"
        }}));
        let Incoming::Request { id, method, params } = rx.try_recv().unwrap() else { panic!() };
        assert_eq!(method, "session/request_permission");
        assert_eq!(params["toolCall"]["title"], "ls -la");
        let options: Vec<&str> = params["options"].as_array().unwrap().iter().map(|o| o["optionId"].as_str().unwrap()).collect();
        assert_eq!(options, ["allow", "always", "deny"]);
        assert!(b.st.lock().open.contains_key(&id.as_u64().unwrap()));
        b.respond(&id, json!({"outcome": {"outcome": "selected", "optionId": "always"}}));
        assert!(b.st.lock().open.is_empty());
    }

    #[test]
    fn questions_become_forms() {
        let input = json!({"questions": [
            {"question": "Which database?", "header": "DB", "multiSelect": false, "options": [{"label": "Postgres", "description": "relational"}, {"label": "SQLite", "description": ""}]},
            {"question": "Which extras?", "header": "Extras", "multiSelect": true, "options": [{"label": "Auth", "description": ""}, {"label": "Cache", "description": ""}]}
        ]});
        let (schema, fields, message) = question_form(&input);
        assert_eq!(message, "Claude has some questions.");
        assert_eq!(schema["properties"]["q0"]["oneOf"][0]["const"], "Postgres");
        assert_eq!(schema["properties"]["q1_1"]["type"], "boolean");
        assert_eq!(fields.len(), 3);
    }

    #[test]
    fn turn_results() {
        let (b, _) = bridge(&["--session-id", "s"]);
        let (tx, rx) = mpsc::channel();
        b.st.lock().turn = Some(tx);
        b.on_message(json!({"type": "result", "subtype": "success", "stop_reason": "end_turn", "is_error": false}));
        assert_eq!(rx.recv().unwrap().unwrap()["stopReason"], "end_turn");
        let (tx, rx) = mpsc::channel();
        b.st.lock().turn = Some(tx);
        b.on_message(json!({"type": "assistant", "message": {"id": "x", "model": "<synthetic>", "content": [{"type": "text", "text": "Not logged in · Please run /login"}]}, "parent_tool_use_id": null}));
        b.on_message(json!({"type": "result", "subtype": "success", "stop_reason": "stop_sequence", "terminal_reason": "api_error"}));
        assert!(rx.recv().unwrap().unwrap_err().is_auth_required());
        let (tx, rx) = mpsc::channel();
        {
            let mut st = b.st.lock();
            st.turn = Some(tx);
            st.cancelled = true;
        }
        b.on_message(json!({"type": "result", "subtype": "error_during_execution", "is_error": true}));
        assert_eq!(rx.recv().unwrap().unwrap()["stopReason"], "cancelled");
    }

    #[test]
    fn images_go_along_as_api_blocks() {
        let text = json!({"type": "text", "text": "hi"});
        assert_eq!(prompt_content(&json!({"prompt": [text]})), json!("hi"));
        let c = prompt_content(&json!({"prompt": [{"type": "image", "mimeType": "image/png", "data": "AA"}, text]}));
        assert_eq!(c, json!([{"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "AA"}}, text]));
    }
}
