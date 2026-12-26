//! The conversation of a chat session (Agent Client Protocol) as the UI shows it: messages,
//! tool calls with their diffs, plans, approvals and questions, plus the session's settings
//! (model, mode, effort …) and slash commands. Built from `session/update` notifications.

use crate::status::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Kept per item; a long tool output or file only needs its beginning in the chat.
const MAX_OUTPUT: usize = 16 * 1024;
const MAX_DIFF: usize = 256 * 1024;
const MAX_ITEMS: usize = 3000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatDiff {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_text: Option<String>,
    pub new_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanEntry {
    pub content: String,
    pub status: String,
    #[serde(default)]
    pub priority: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PermissionOption {
    pub option_id: String,
    pub name: String,
    /// allow_once, allow_always, reject_once or reject_always.
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ChatItem {
    #[serde(rename_all = "camelCase")]
    User {
        id: String,
        text: String,
        at: u64,
        /// Sent while the agent was working (added to the running turn).
        #[serde(default)]
        steered: bool,
        /// The project's files before this message (`hearth_git::checkpoint`).
        #[serde(default)]
        checkpoint: Option<String>,
        /// Number of images sent along.
        #[serde(default)]
        images: usize,
    },
    #[serde(rename_all = "camelCase")]
    Agent { id: String, text: String, at: u64 },
    #[serde(rename_all = "camelCase")]
    Thought { id: String, text: String },
    #[serde(rename_all = "camelCase")]
    Tool {
        id: String,
        call_id: String,
        title: String,
        #[serde(default)]
        kind: String,
        /// pending, in_progress, completed or failed.
        status: String,
        #[serde(default)]
        locations: Vec<String>,
        #[serde(default)]
        output: String,
        #[serde(default)]
        diffs: Vec<ChatDiff>,
    },
    #[serde(rename_all = "camelCase")]
    Plan { id: String, entries: Vec<PlanEntry> },
    /// The agent asks to run a tool. `choice` is the chosen option, or "cancelled".
    #[serde(rename_all = "camelCase")]
    Permission {
        id: String,
        request: Value,
        title: String,
        #[serde(default)]
        call_id: Option<String>,
        options: Vec<PermissionOption>,
        #[serde(default)]
        choice: Option<String>,
    },
    /// A structured question (ACP elicitation, form mode). `answer` is a short summary.
    #[serde(rename_all = "camelCase")]
    Question {
        id: String,
        request: Value,
        message: String,
        schema: Value,
        #[serde(default)]
        answer: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Notice { id: String, level: String, text: String },
}

impl ChatItem {
    pub fn id(&self) -> &str {
        match self {
            ChatItem::User { id, .. }
            | ChatItem::Agent { id, .. }
            | ChatItem::Thought { id, .. }
            | ChatItem::Tool { id, .. }
            | ChatItem::Plan { id, .. }
            | ChatItem::Permission { id, .. }
            | ChatItem::Question { id, .. }
            | ChatItem::Notice { id, .. } => id,
        }
    }

    fn set_id(&mut self, new: String) {
        match self {
            ChatItem::User { id, .. }
            | ChatItem::Agent { id, .. }
            | ChatItem::Thought { id, .. }
            | ChatItem::Tool { id, .. }
            | ChatItem::Plan { id, .. }
            | ChatItem::Permission { id, .. }
            | ChatItem::Question { id, .. }
            | ChatItem::Notice { id, .. } => *id = new,
        }
    }

    /// An approval or question still waiting for the user.
    pub fn is_open(&self) -> bool {
        matches!(
            self,
            ChatItem::Permission { choice: None, .. } | ChatItem::Question { answer: None, .. }
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigChoice {
    pub value: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Short extra label, e.g. Copilot's premium request multiplier ("15x").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

/// One session setting the agent offers (ACP `configOptions`, type select). Agents that still
/// use the older `modes`/`models` lists get them as options with `legacy` set.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigOption {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    pub current: String,
    pub choices: Vec<ConfigChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatCommand {
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatMeta {
    #[serde(default)]
    pub options: Vec<ConfigOption>,
    #[serde(default)]
    pub commands: Vec<ChatCommand>,
    /// Name and version the agent reported.
    #[serde(default)]
    pub agent: Option<String>,
    /// A prompt turn is running.
    #[serde(default)]
    pub busy: bool,
    /// Connected and a session is open.
    #[serde(default)]
    pub connected: bool,
    /// Messages can join a running turn (`_session/steering`).
    #[serde(default)]
    pub steering: bool,
    /// Messages can carry images.
    #[serde(default)]
    pub images: bool,
    /// The agent refused to open a session without a login.
    #[serde(default)]
    pub needs_login: bool,
    /// Context window use, as the agent reports it (`usage_update`).
    #[serde(default)]
    pub usage: Option<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub items: Vec<ChatItem>,
    pub meta: ChatMeta,
    #[serde(default)]
    next: u64,
    /// Items before a `session/load`, kept in case the agent replays nothing.
    #[serde(skip)]
    stash: Option<Vec<ChatItem>>,
}

/// What one update changed.
#[derive(Debug, Default)]
pub struct Applied {
    /// Indices of items that are new or changed.
    pub items: Vec<usize>,
    pub meta: bool,
    pub title: Option<String>,
    /// A tool that edits, moves or deletes files finished.
    pub files: bool,
}

pub fn text_of(block: &Value) -> String {
    match block.get("type").and_then(Value::as_str) {
        Some("text") => block
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        Some("resource_link") => {
            let uri = s(block, "uri");
            let name = block
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&uri)
                .to_string();
            format!("[{name}]({uri})")
        }
        Some("resource") => block
            .pointer("/resource/text")
            .and_then(Value::as_str)
            .map(String::from)
            .unwrap_or_else(|| {
                block
                    .pointer("/resource/uri")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            }),
        Some("image") => "[image]".into(),
        Some("audio") => "[audio]".into(),
        _ => String::new(),
    }
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn opt(v: &Value, k: &str) -> Option<String> {
    v.get(k)
        .and_then(Value::as_str)
        .filter(|x| !x.is_empty())
        .map(String::from)
}

/// Copilot ends a turn with a `task_complete` tool ("Task completion"); its summary is the
/// answer, not a tool to inspect.
pub fn is_completion(title: &str) -> bool {
    let t = title.trim().to_lowercase().replace(['_', '-'], " ");
    matches!(t.as_str(), "task complete" | "task completion" | "task completed" | "complete task")
}

/// The summary a completion tool carries in its arguments or result, when it has no content.
fn completion_text(u: &Value) -> Option<String> {
    for v in [u.get("rawInput"), u.get("rawOutput")].into_iter().flatten() {
        if let Some(t) = v.as_str().filter(|t| !t.trim().is_empty()) {
            return Some(t.to_string());
        }
        for k in ["summary", "message", "result", "content", "text"] {
            if let Some(t) = v.get(k).and_then(Value::as_str).filter(|t| !t.trim().is_empty()) {
                return Some(t.to_string());
            }
        }
    }
    None
}

fn cut(mut text: String, max: usize) -> String {
    if text.len() > max {
        let mut end = max;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("\n…");
    }
    text
}

impl ConfigOption {
    fn choices_of(list: &Value, group: Option<String>, out: &mut Vec<ConfigChoice>) {
        for c in list.as_array().into_iter().flatten() {
            // Grouped options: {group, name, options: [...]}.
            if let Some(inner) = c.get("options") {
                Self::choices_of(inner, opt(c, "name").or_else(|| opt(c, "group")), out);
                continue;
            }
            let Some(value) = opt(c, "value") else { continue };
            if out.iter().any(|x| x.value == value) {
                continue;
            }
            out.push(ConfigChoice {
                name: opt(c, "name").unwrap_or_else(|| value.clone()),
                value,
                description: opt(c, "description"),
                badge: c
                    .pointer("/_meta/copilotUsage")
                    .and_then(Value::as_str)
                    .map(String::from),
                group: group.clone(),
            });
        }
    }

    fn parse(v: &Value) -> Option<ConfigOption> {
        if v.get("type")
            .and_then(Value::as_str)
            .is_some_and(|t| t != "select")
        {
            return None;
        }
        let mut choices = vec![];
        Self::choices_of(v.get("options")?, None, &mut choices);
        Some(ConfigOption {
            id: opt(v, "id")?,
            name: opt(v, "name").unwrap_or_default(),
            description: opt(v, "description"),
            category: opt(v, "category"),
            current: v
                .get("currentValue")
                .map(|c| c.as_str().map(String::from).unwrap_or_else(|| c.to_string()))
                .unwrap_or_default(),
            choices,
            legacy: None,
        })
    }
}

impl ChatMeta {
    /// Reads `configOptions` (and the older `modes`/`models`) from a session/new or
    /// session/load result.
    pub fn set_session(&mut self, result: &Value) {
        self.options.clear();
        if let Some(list) = result.get("configOptions").and_then(Value::as_array) {
            self.options = list.iter().filter_map(ConfigOption::parse).collect();
        }
        let has = |opts: &[ConfigOption], cat: &str| {
            opts.iter()
                .any(|o| o.category.as_deref() == Some(cat) || o.id == cat)
        };
        if let Some(modes) = result.get("modes").filter(|_| !has(&self.options, "mode")) {
            let mut choices = vec![];
            for m in modes
                .get("availableModes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(v) = opt(m, "id") {
                    choices.push(ConfigChoice {
                        name: opt(m, "name").unwrap_or(v.clone()),
                        value: v,
                        description: opt(m, "description"),
                        badge: None,
                        group: None,
                    });
                }
            }
            if !choices.is_empty() {
                self.options.insert(
                    0,
                    ConfigOption {
                        id: "mode".into(),
                        name: "Mode".into(),
                        description: None,
                        category: Some("mode".into()),
                        current: s(modes, "currentModeId"),
                        choices,
                        legacy: Some("mode".into()),
                    },
                );
            }
        }
        if let Some(models) = result.get("models").filter(|_| !has(&self.options, "model")) {
            let mut choices = vec![];
            for m in models
                .get("availableModels")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(v) = opt(m, "modelId") {
                    if choices.iter().any(|c: &ConfigChoice| c.value == v) {
                        continue;
                    }
                    choices.push(ConfigChoice {
                        name: opt(m, "name").unwrap_or(v.clone()),
                        value: v,
                        description: opt(m, "description"),
                        badge: m
                            .pointer("/_meta/copilotUsage")
                            .and_then(Value::as_str)
                            .map(String::from),
                        group: None,
                    });
                }
            }
            if !choices.is_empty() {
                self.options.push(ConfigOption {
                    id: "model".into(),
                    name: "Model".into(),
                    description: None,
                    category: Some("model".into()),
                    current: s(models, "currentModelId"),
                    choices,
                    legacy: Some("model".into()),
                });
            }
        }
    }

    pub fn set_current(&mut self, id: &str, value: &str) {
        if let Some(o) = self.options.iter_mut().find(|o| o.id == id) {
            o.current = value.into();
        }
    }
}

impl Chat {
    pub fn push(&mut self, mut item: ChatItem) -> usize {
        self.next += 1;
        item.set_id(format!("i{}", self.next));
        self.items.push(item);
        if self.items.len() > MAX_ITEMS {
            self.items.drain(..self.items.len() - MAX_ITEMS);
        }
        self.items.len() - 1
    }

    pub fn notice(&mut self, level: &str, text: impl Into<String>) -> usize {
        self.push(ChatItem::Notice {
            id: String::new(),
            level: level.into(),
            text: text.into(),
        })
    }

    pub fn user(&mut self, text: &str, steered: bool, images: usize) -> usize {
        self.push(ChatItem::User {
            id: String::new(),
            text: text.into(),
            at: now_ms(),
            steered,
            checkpoint: None,
            images,
        })
    }

    /// Notes the checkpoint made for the message that starts the current turn.
    pub fn set_checkpoint(&mut self, id: String) -> Option<ChatItem> {
        let item = self.items.iter_mut().rev().find(|i| matches!(i, ChatItem::User { .. }))?;
        if let ChatItem::User { checkpoint, .. } = item {
            *checkpoint = Some(id);
        }
        Some(item.clone())
    }

    /// The agent replays the conversation on `session/load`: start from an empty list.
    pub fn begin_replay(&mut self) {
        self.stash = Some(std::mem::take(&mut self.items));
    }

    /// After the load: keep the replay, or the old items when the agent replayed nothing.
    pub fn end_replay(&mut self, loaded: bool) {
        let Some(old) = self.stash.take() else { return };
        if !loaded || self.items.is_empty() {
            self.items = old;
            return;
        }
        // The agent only knows its messages: checkpoints and images come from our copy.
        let mut from = 0;
        for o in &old {
            let ChatItem::User { text, checkpoint, images, .. } = o else { continue };
            let found = self.items.iter().skip(from).position(|i| matches!(i, ChatItem::User { text: t, .. } if t.trim() == text.trim()));
            let Some(n) = found.map(|n| n + from) else { continue };
            if let ChatItem::User { checkpoint: c, images: m, .. } = &mut self.items[n] {
                *c = checkpoint.clone();
                *m = *images;
            }
            from = n + 1;
        }
    }

    pub fn replaying(&self) -> bool {
        self.stash.is_some()
    }

    /// The last agent text of the current turn (summary for the session list).
    pub fn last_reply(&self) -> Option<String> {
        for it in self.items.iter().rev() {
            match it {
                ChatItem::Agent { text, .. } if !text.trim().is_empty() => {
                    return hearth_core::text::clean_spaced(Some(text), 140);
                }
                ChatItem::Tool { title, output, .. } if is_completion(title) && !output.trim().is_empty() => {
                    return hearth_core::text::clean_spaced(Some(output), 140);
                }
                ChatItem::User { .. } => return None,
                _ => {}
            }
        }
        None
    }

    fn find_tool(&self, call: &str) -> Option<usize> {
        self.items
            .iter()
            .rposition(|i| matches!(i, ChatItem::Tool { call_id, .. } if call_id == call))
    }

    /// Appends a streamed chunk to the last item when it is of the same kind.
    fn chunk(&mut self, kind: &str, text: String) -> usize {
        if let Some(last) = self.items.last_mut() {
            match (kind, last) {
                ("agent", ChatItem::Agent { text: t, .. })
                | ("thought", ChatItem::Thought { text: t, .. })
                | ("user", ChatItem::User { text: t, .. }) => {
                    t.push_str(&text);
                    return self.items.len() - 1;
                }
                _ => {}
            }
        }
        let item = match kind {
            "agent" => ChatItem::Agent {
                id: String::new(),
                text,
                at: now_ms(),
            },
            "thought" => ChatItem::Thought {
                id: String::new(),
                text,
            },
            _ => ChatItem::User {
                id: String::new(),
                text,
                at: now_ms(),
                steered: false,
                checkpoint: None,
                images: 0,
            },
        };
        self.push(item)
    }

    fn tool_fields(item: &mut ChatItem, u: &Value) -> bool {
        let ChatItem::Tool {
            title,
            kind,
            status,
            locations,
            output,
            diffs,
            ..
        } = item
        else {
            return false;
        };
        if let Some(t) = opt(u, "title") {
            *title = t;
        }
        if let Some(k) = opt(u, "kind") {
            *kind = k;
        }
        if let Some(st) = opt(u, "status") {
            *status = st;
        }
        if let Some(locs) = u.get("locations").and_then(Value::as_array) {
            *locations = locs.iter().filter_map(|l| opt(l, "path")).collect();
        }
        if let Some(content) = u.get("content").and_then(Value::as_array) {
            let mut text = String::new();
            let mut ds = vec![];
            for c in content {
                match c.get("type").and_then(Value::as_str) {
                    Some("content") => {
                        let t = c.get("content").map(text_of).unwrap_or_default();
                        if !t.is_empty() {
                            if !text.is_empty() {
                                text.push('\n');
                            }
                            text.push_str(&t);
                        }
                    }
                    Some("diff") => ds.push(ChatDiff {
                        path: s(c, "path"),
                        old_text: c
                            .get("oldText")
                            .and_then(Value::as_str)
                            .map(|t| cut(t.into(), MAX_DIFF)),
                        new_text: cut(s(c, "newText"), MAX_DIFF),
                    }),
                    _ => {}
                }
            }
            *output = cut(text, MAX_OUTPUT);
            *diffs = ds;
        }
        let done = matches!(status.as_str(), "completed" | "failed");
        done && (matches!(kind.as_str(), "edit" | "delete" | "move") || !diffs.is_empty())
    }

    /// Applies one `session/update` notification's `update` object.
    pub fn apply(&mut self, u: &Value) -> Applied {
        let mut a = Applied::default();
        let kind = s(u, "sessionUpdate");
        match kind.as_str() {
            "agent_message_chunk" | "agent_thought_chunk" | "user_message_chunk" => {
                // Outside a replay, our own prompts are already in the list.
                if kind == "user_message_chunk" && !self.replaying() {
                    return a;
                }
                let text = u.get("content").map(text_of).unwrap_or_default();
                if text.is_empty() {
                    return a;
                }
                let k = match kind.as_str() {
                    "agent_message_chunk" => "agent",
                    "agent_thought_chunk" => "thought",
                    _ => "user",
                };
                a.items.push(self.chunk(k, text));
            }
            "tool_call" | "tool_call_update" => {
                let call = s(u, "toolCallId");
                let idx = match self.find_tool(&call) {
                    Some(i) => i,
                    None => self.push(ChatItem::Tool {
                        id: String::new(),
                        call_id: call,
                        title: opt(u, "title").unwrap_or_else(|| "Tool".into()),
                        kind: String::new(),
                        status: "pending".into(),
                        locations: vec![],
                        output: String::new(),
                        diffs: vec![],
                    }),
                };
                a.files = Self::tool_fields(&mut self.items[idx], u);
                if let ChatItem::Tool { title, output, .. } = &mut self.items[idx] {
                    if output.is_empty() && is_completion(title) {
                        if let Some(t) = completion_text(u) {
                            *output = cut(t, MAX_OUTPUT);
                        }
                    }
                }
                a.items.push(idx);
            }
            "plan" => {
                let entries: Vec<PlanEntry> = u
                    .get("entries")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|e| PlanEntry {
                        content: s(e, "content"),
                        status: s(e, "status"),
                        priority: s(e, "priority"),
                    })
                    .collect();
                // One plan per turn: replaced as the agent works through it.
                let turn_start = self
                    .items
                    .iter()
                    .rposition(|i| matches!(i, ChatItem::User { .. }))
                    .unwrap_or(0);
                let existing = self
                    .items
                    .iter()
                    .rposition(|i| matches!(i, ChatItem::Plan { .. }))
                    .filter(|i| *i >= turn_start);
                let idx = match existing {
                    Some(i) => {
                        self.items[i] = ChatItem::Plan {
                            id: self.items[i].id().to_string(),
                            entries,
                        };
                        i
                    }
                    None => self.push(ChatItem::Plan {
                        id: String::new(),
                        entries,
                    }),
                };
                a.items.push(idx);
            }
            "available_commands_update" => {
                self.meta.commands = u
                    .get("availableCommands")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|c| {
                        Some(ChatCommand {
                            name: opt(c, "name")?,
                            description: s(c, "description"),
                            hint: c.pointer("/input/hint").and_then(Value::as_str).map(String::from),
                        })
                    })
                    .collect();
                a.meta = true;
            }
            "config_option_update" => {
                if let Some(list) = u.get("configOptions") {
                    let legacy: Vec<ConfigOption> = self
                        .meta
                        .options
                        .iter()
                        .filter(|o| o.legacy.is_some())
                        .cloned()
                        .collect();
                    self.meta.set_session(&json!({ "configOptions": list }));
                    for l in legacy {
                        if !self.meta.options.iter().any(|o| o.id == l.id) {
                            self.meta.options.push(l);
                        }
                    }
                    a.meta = true;
                }
            }
            "current_mode_update" => {
                let mode = opt(u, "currentModeId")
                    .or_else(|| opt(u, "modeId"))
                    .unwrap_or_default();
                if let Some(o) =
                    self.meta.options.iter_mut().find(|o| {
                        o.legacy.as_deref() == Some("mode") || o.category.as_deref() == Some("mode")
                    })
                {
                    o.current = mode;
                    a.meta = true;
                }
            }
            "session_info_update" => {
                a.title = opt(u, "title");
            }
            "usage_update" => {
                self.meta.usage = Some(u.clone());
                a.meta = true;
            }
            _ => {}
        }
        a
    }

    pub fn add_permission(&mut self, request: Value, params: &Value) -> (usize, String) {
        let tool = params.get("toolCall").cloned().unwrap_or(Value::Null);
        let call_id = opt(&tool, "toolCallId");
        // The tool call usually exists already; refresh it with what the request carries.
        if let Some(i) = call_id.as_deref().and_then(|c| self.find_tool(c)) {
            Self::tool_fields(&mut self.items[i], &tool);
        }
        let title = opt(&tool, "title")
            .or_else(|| {
                call_id
                    .as_deref()
                    .and_then(|c| self.find_tool(c))
                    .and_then(|i| match &self.items[i] {
                        ChatItem::Tool { title, .. } => Some(title.clone()),
                        _ => None,
                    })
            })
            .unwrap_or_else(|| "Use a tool".into());
        let options = params
            .get("options")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|o| {
                Some(PermissionOption {
                    option_id: opt(o, "optionId")?,
                    name: s(o, "name"),
                    kind: s(o, "kind"),
                })
            })
            .collect();
        let idx = self.push(ChatItem::Permission {
            id: String::new(),
            request,
            title: title.clone(),
            call_id,
            options,
            choice: None,
        });
        (idx, title)
    }

    pub fn add_question(&mut self, request: Value, params: &Value) -> (usize, String) {
        let message = opt(params, "message").unwrap_or_else(|| "The agent has a question.".into());
        let schema = params.get("requestedSchema").cloned().unwrap_or(Value::Null);
        let idx = self.push(ChatItem::Question {
            id: String::new(),
            request,
            message: message.clone(),
            schema,
            answer: None,
        });
        (idx, message)
    }

    pub fn index_of(&self, item: &str) -> Option<usize> {
        self.items.iter().position(|i| i.id() == item)
    }

    /// Marks every open approval and question as cancelled; returns their requests with the
    /// answer ACP expects for a cancellation.
    pub fn cancel_open(&mut self) -> Vec<(usize, Value, Value)> {
        let mut out = vec![];
        for (i, it) in self.items.iter_mut().enumerate() {
            match it {
                ChatItem::Permission { request, choice, .. } if choice.is_none() => {
                    *choice = Some("cancelled".into());
                    out.push((
                        i,
                        request.clone(),
                        json!({ "outcome": { "outcome": "cancelled" } }),
                    ));
                }
                ChatItem::Question { request, answer, .. } if answer.is_none() => {
                    *answer = Some("cancelled".into());
                    out.push((i, request.clone(), json!({ "action": "cancel" })));
                }
                _ => {}
            }
        }
        out
    }

    pub fn has_open(&self) -> bool {
        self.items.iter().any(ChatItem::is_open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_tool_carries_the_answer() {
        let mut c = Chat::default();
        c.user("hi", false, 0);
        c.apply(&json!({"sessionUpdate": "tool_call", "toolCallId": "t", "title": "task_complete", "kind": "other",
            "status": "pending", "rawInput": {"summary": "| A | B |\n|---|---|\n| 1 | 2 |"}}));
        c.apply(&json!({"sessionUpdate": "tool_call_update", "toolCallId": "t", "status": "completed"}));
        let ChatItem::Tool { output, .. } = &c.items[1] else { panic!() };
        assert!(output.starts_with("| A | B |"));
        assert_eq!(c.last_reply().as_deref(), Some("| A | B | |---|---| | 1 | 2 |"));
        assert!(is_completion("Task completion") && is_completion("task_complete") && !is_completion("Read file"));
    }

    #[test]
    fn chunks_join_into_one_message() {
        let mut c = Chat::default();
        c.user("hi", false, 0);
        c.apply(
            &(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Hel"}})),
        );
        c.apply(
            &(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "lo"}})),
        );
        assert_eq!(c.items.len(), 2);
        assert!(matches!(&c.items[1], ChatItem::Agent { text, .. } if text == "Hello"));
        assert_eq!(c.last_reply().as_deref(), Some("Hello"));
        // Echoed user chunks are ignored outside a replay.
        c.apply(&(json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "hi"}})));
        assert_eq!(c.items.len(), 2);
    }

    #[test]
    fn tool_calls_update_in_place_and_report_edits() {
        let mut c = Chat::default();
        c.apply(&json!({"sessionUpdate": "tool_call", "toolCallId": "t1", "title": "Edit a.rs", "kind": "edit", "status": "pending"}));
        let a = c.apply(&json!({"sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "completed",
            "content": [{"type": "diff", "path": "/p/a.rs", "oldText": "a", "newText": "b"}], "locations": [{"path": "/p/a.rs"}]}));
        assert!(a.files);
        assert_eq!(c.items.len(), 1);
        match &c.items[0] {
            ChatItem::Tool {
                status,
                diffs,
                locations,
                title,
                ..
            } => {
                assert_eq!(status, "completed");
                assert_eq!(diffs[0].new_text, "b");
                assert_eq!(locations, &vec!["/p/a.rs".to_string()]);
                assert_eq!(title, "Edit a.rs");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn plan_is_replaced_within_a_turn() {
        let mut c = Chat::default();
        c.user("go", false, 0);
        c.apply(&json!({"sessionUpdate": "plan", "entries": [{"content": "a", "status": "pending", "priority": "high"}]}));
        c.apply(&json!({"sessionUpdate": "plan", "entries": [{"content": "a", "status": "completed", "priority": "high"}]}));
        assert_eq!(c.items.len(), 2);
        c.user("next", false, 0);
        c.apply(&json!({"sessionUpdate": "plan", "entries": []}));
        assert_eq!(c.items.len(), 4);
    }

    #[test]
    fn copilot_session_options() {
        let mut m = ChatMeta::default();
        m.set_session(&json!({
            "models": {"availableModels": [{"modelId": "auto", "name": "Auto"}], "currentModelId": "auto"},
            "configOptions": [
                {"type": "select", "id": "mode", "name": "Mode", "category": "mode", "currentValue": "agent",
                 "options": [{"value": "agent", "name": "Agent"}, {"value": "plan", "name": "Plan"}]},
                {"type": "select", "id": "model", "name": "Model", "category": "model", "currentValue": "x",
                 "options": [{"value": "auto", "name": "Auto"}, {"value": "auto", "name": "Auto"},
                             {"value": "x", "name": "X", "_meta": {"copilotUsage": "15x"}}]}
            ]
        }));
        // configOptions win over the older models list; duplicates are dropped.
        assert_eq!(m.options.len(), 2);
        let model = m.options.iter().find(|o| o.id == "model").unwrap();
        assert_eq!(model.choices.len(), 2);
        assert_eq!(model.choices[1].badge.as_deref(), Some("15x"));
        assert!(model.legacy.is_none());
    }

    #[test]
    fn legacy_modes_become_an_option() {
        let mut m = ChatMeta::default();
        m.set_session(&json!({"modes": {"currentModeId": "build", "availableModes": [{"id": "build", "name": "Build"}, {"id": "plan", "name": "Plan"}]}}));
        assert_eq!(m.options[0].legacy.as_deref(), Some("mode"));
        assert_eq!(m.options[0].current, "build");
    }

    #[test]
    fn permissions_and_cancel() {
        let mut c = Chat::default();
        c.apply(&json!({"sessionUpdate": "tool_call", "toolCallId": "t1", "title": "Run npm test", "kind": "execute", "status": "pending"}));
        let (_, title) = c.add_permission(json!(5), &json!({"toolCall": {"toolCallId": "t1"}, "options": [
            {"optionId": "a", "name": "Allow", "kind": "allow_once"}, {"optionId": "r", "name": "Reject", "kind": "reject_once"}]}));
        assert_eq!(title, "Run npm test");
        assert!(c.has_open());
        let open = c.cancel_open();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].1, json!(5));
        assert_eq!(open[0].2["outcome"]["outcome"], "cancelled");
        assert!(!c.has_open());
    }

    #[test]
    fn replay_keeps_old_items_when_nothing_comes() {
        let mut c = Chat::default();
        c.user("old", false, 0);
        c.begin_replay();
        c.end_replay(true);
        assert_eq!(c.items.len(), 1);
        c.begin_replay();
        c.apply(
            &json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "replayed"}}),
        );
        c.end_replay(true);
        assert!(matches!(&c.items[0], ChatItem::User { text, .. } if text == "replayed"));
    }

    #[test]
    fn replay_keeps_checkpoints_and_image_counts() {
        let mut c = Chat::default();
        for (i, t) in ["go on", "other", "go on"].into_iter().enumerate() {
            c.user(t, false, i);
            c.set_checkpoint(format!("c{i}"));
        }
        c.begin_replay();
        for t in ["go on", "go on"] {
            c.apply(&json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": t}}));
            c.apply(&json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "ok"}}));
        }
        c.end_replay(true);
        let got: Vec<_> = c
            .items
            .iter()
            .filter_map(|i| match i {
                ChatItem::User { checkpoint, images, .. } => Some((checkpoint.clone().unwrap(), *images)),
                _ => None,
            })
            .collect();
        assert_eq!(got, [("c0".to_string(), 0), ("c2".to_string(), 2)], "same texts keep their order");
    }

    #[test]
    fn round_trips_as_json() {
        let mut c = Chat::default();
        c.user("x", false, 0);
        c.notice("info", "y");
        let back: Chat = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back.items, c.items);
        assert_eq!(back.items[1].id(), "i2");
    }
}
