//! Agent hooks (Kiro format): automations that react to what an agent did in the project.
//! When a turn ends, Hearth looks at the files the agent created, saved or deleted and at
//! hooks listening for the turn's end, then sends the hook's prompt to that agent or runs its
//! command in Hearth's sandbox. Hooks live in `.hearth/hooks/*.json` and `.kiro/hooks/`.
//!
//! Loops are ruled out: a turn that a hook started never triggers hooks itself. Hook files come
//! from the repository (and the agent can write them), so a file only runs after the user
//! allowed exactly that content (`HookTrust`, stored outside the project).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum HookTrigger {
    FileSave,
    FileCreate,
    FileDelete,
    Stop,
    Manual,
}

impl HookTrigger {
    /// Accepts Kiro's spellings (current and the older `.kiro.hook` format).
    pub fn from_kiro(raw: &str) -> Option<Self> {
        match raw.to_lowercase().as_str() {
            "filesave" | "postfilesave" | "fileedited" | "filesaved" => Some(Self::FileSave),
            "filecreate" | "filecreated" => Some(Self::FileCreate),
            "filedelete" | "filedeleted" => Some(Self::FileDelete),
            "stop" | "agentstop" => Some(Self::Stop),
            "manual" | "usertriggered" => Some(Self::Manual),
            _ => None,
        }
    }
    pub fn raw(self) -> &'static str {
        match self {
            Self::FileSave => "FileSave",
            Self::FileCreate => "FileCreate",
            Self::FileDelete => "FileDelete",
            Self::Stop => "Stop",
            Self::Manual => "Manual",
        }
    }
    pub fn is_file_trigger(self) -> bool {
        matches!(self, Self::FileSave | Self::FileCreate | Self::FileDelete)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum FileChange {
    Saved,
    Created,
    Deleted,
}

impl FileChange {
    pub fn trigger(self) -> HookTrigger {
        match self {
            Self::Saved => HookTrigger::FileSave,
            Self::Created => HookTrigger::FileCreate,
            Self::Deleted => HookTrigger::FileDelete,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum HookAction {
    Agent { prompt: String },
    Command { command: String, timeout: Option<u64> },
    Unsupported { raw: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentHook {
    /// File it comes from, relative to the project.
    pub file: String,
    pub index: usize,
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub enabled: bool,
    pub trigger: Option<HookTrigger>,
    pub raw_trigger: String,
    /// Regular expression matched against the project-relative path; `None` = every file.
    pub matcher: Option<String>,
    pub action: HookAction,
    pub supported: bool,
    pub trusted: bool,
}

impl AgentHook {
    pub fn matches(&self, path: &str) -> bool {
        match self.matcher.as_deref().filter(|m| !m.is_empty()) {
            None => true,
            Some(m) => regex::Regex::new(m).map(|re| re.is_match(path)).unwrap_or(false),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct HookFileProblem {
    pub file: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct HookSet {
    pub hooks: Vec<AgentHook>,
    pub problems: Vec<HookFileProblem>,
    /// File (relative) → SHA-256 of its content, for trust.
    pub hashes: BTreeMap<String, String>,
}

pub const HEARTH_DIR: &str = ".hearth/hooks";
pub const KIRO_DIR: &str = ".kiro/hooks";

pub fn hash(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

pub fn load(root: &str) -> HookSet {
    let trust = HookTrust::load();
    let mut set = HookSet::default();
    for dir in [HEARTH_DIR, KIRO_DIR] {
        let base = Path::new(root).join(dir);
        let Ok(rd) = std::fs::read_dir(&base) else { continue };
        let mut names: Vec<String> = rd
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
            .filter(|n| n.ends_with(".json") || n.ends_with(".kiro.hook"))
            .collect();
        names.sort();
        for name in names {
            let rel = format!("{dir}/{name}");
            let Ok(data) = std::fs::read(base.join(&name)) else { continue };
            let h = hash(&data);
            let trusted = trust.is_trusted(&rel, root, &h);
            set.hashes.insert(rel.clone(), h);
            match parse(&data, &rel) {
                Ok(mut hooks) => {
                    for hk in &mut hooks {
                        hk.trusted = trusted;
                    }
                    set.hooks.extend(hooks)
                }
                Err(message) => set.problems.push(HookFileProblem { file: rel, message }),
            }
        }
    }
    set
}

/// Reads `{"version": "v1", "hooks": [...]}` or the older single-hook `{"when", "then"}` form.
pub fn parse(data: &[u8], file: &str) -> Result<Vec<AgentHook>, String> {
    let json: Value = serde_json::from_slice(data).map_err(|e| e.to_string())?;
    let Some(obj) = json.as_object() else { return Err("Not a JSON object".into()) };
    if let Some(list) = obj.get("hooks").and_then(Value::as_array) {
        return Ok(list
            .iter()
            .enumerate()
            .map(|(i, h)| hook_from(h.as_object().cloned().unwrap_or_default(), file, i))
            .collect());
    }
    if obj.contains_key("when") && obj.contains_key("then") {
        return Ok(vec![legacy_hook(obj, file)]);
    }
    Err("No “hooks” list found".into())
}

fn finish(file: &str, index: usize, name: String, description: Option<String>, enabled: bool, raw: String,
          matcher: Option<String>, action: HookAction) -> AgentHook {
    let trigger = HookTrigger::from_kiro(&raw);
    let supported = trigger.is_some() && !matches!(action, HookAction::Unsupported { .. });
    AgentHook {
        file: file.into(),
        index,
        id: format!("{file}#{index}"),
        name,
        description,
        enabled,
        trigger,
        raw_trigger: raw,
        matcher,
        action,
        supported,
        trusted: false,
    }
}

fn hook_from(h: Map<String, Value>, file: &str, index: usize) -> AgentHook {
    let s = |v: Option<&Value>| v.and_then(Value::as_str).map(String::from);
    let raw = s(h.get("trigger")).unwrap_or_default();
    let a = h.get("action").and_then(Value::as_object).cloned().unwrap_or_default();
    let ty = s(a.get("type")).unwrap_or_else(|| "agent".into()).to_lowercase();
    let action = if (ty == "agent" || ty == "askagent") && a.get("prompt").is_some_and(Value::is_string) {
        HookAction::Agent { prompt: s(a.get("prompt")).unwrap() }
    } else if (ty == "command" || ty == "runcommand") && a.get("command").is_some_and(Value::is_string) {
        HookAction::Command {
            command: s(a.get("command")).unwrap(),
            timeout: a.get("timeout").or(h.get("timeout")).and_then(Value::as_u64),
        }
    } else {
        HookAction::Unsupported { raw: ty }
    };
    finish(
        file,
        index,
        s(h.get("name")).unwrap_or_else(|| format!("Hook {}", index + 1)),
        s(h.get("description")),
        h.get("enabled").and_then(Value::as_bool).unwrap_or(true),
        raw,
        s(h.get("matcher")),
        action,
    )
}

fn legacy_hook(json: &Map<String, Value>, file: &str) -> AgentHook {
    let when = json.get("when").and_then(Value::as_object).cloned().unwrap_or_default();
    let then = json.get("then").and_then(Value::as_object).cloned().unwrap_or_default();
    let raw = when.get("type").and_then(Value::as_str).unwrap_or("").to_string();
    let patterns: Vec<String> =
        when.get("patterns").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let action = if let Some(p) = then.get("prompt").and_then(Value::as_str) {
        HookAction::Agent { prompt: p.into() }
    } else if let Some(c) = then.get("command").and_then(Value::as_str) {
        HookAction::Command { command: c.into(), timeout: None }
    } else {
        HookAction::Unsupported { raw: then.get("type").and_then(Value::as_str).unwrap_or("").into() }
    };
    let matcher = if patterns.is_empty() {
        None
    } else {
        Some(patterns.iter().map(|g| format!("(?:{})", glob_to_regex(g))).collect::<Vec<_>>().join("|"))
    };
    finish(
        file,
        0,
        json.get("name").and_then(Value::as_str).unwrap_or(file).into(),
        json.get("description").and_then(Value::as_str).map(String::from),
        json.get("enabled").and_then(Value::as_bool).unwrap_or(true),
        raw,
        matcher,
        action,
    )
}

/// `src/**/*.ts` → `^src/(?:.*/)?[^/]*\.ts$`.
pub fn glob_to_regex(glob: &str) -> String {
    let mut out = String::from("^");
    let chars: Vec<char> = glob.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
            if i + 2 < chars.len() && chars[i + 2] == '/' {
                out.push_str("(?:.*/)?");
                i += 3;
            } else {
                out.push_str(".*");
                i += 2;
            }
            continue;
        }
        match c {
            '*' => out.push_str("[^/]*"),
            '?' => out.push_str("[^/]"),
            '.' | '(' | ')' | '+' | '|' | '^' | '$' | '[' | ']' | '{' | '}' | '\\' => {
                out.push('\\');
                out.push(c)
            }
            _ => out.push(c),
        }
        i += 1;
    }
    out.push('$');
    out
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewHook {
    pub name: String,
    pub description: Option<String>,
    pub trigger: HookTrigger,
    pub matcher: Option<String>,
    /// Prompt for the agent, or the command.
    pub body: String,
    pub is_command: bool,
}

fn slug(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if s.is_empty() { "hook".into() } else { s.chars().take(48).collect() }
}

fn write_json(value: &Value, path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, serde_json::to_vec_pretty(value)?)
}

/// Writes a new hook file into `.hearth/hooks/` and trusts it (the user wrote it here).
pub fn create(new: &NewHook, root: &str) -> Result<String, String> {
    if new.name.trim().is_empty() {
        return Err("The hook needs a name.".into());
    }
    if let Some(m) = new.matcher.as_deref().filter(|m| !m.is_empty()) {
        regex::Regex::new(m).map_err(|e| format!("Invalid pattern: {e}"))?;
    }
    let base = Path::new(root).join(HEARTH_DIR);
    let mut name = format!("{}.json", slug(&new.name));
    let mut n = 2;
    while base.join(&name).exists() {
        name = format!("{}-{n}.json", slug(&new.name));
        n += 1;
    }
    let action = if new.is_command {
        json!({"type": "command", "command": new.body})
    } else {
        json!({"type": "agent", "prompt": new.body})
    };
    let mut hook = json!({"name": new.name, "trigger": new.trigger.raw(), "enabled": true, "action": action});
    if let Some(d) = new.description.as_deref().filter(|d| !d.is_empty()) {
        hook["description"] = json!(d);
    }
    if let Some(m) = new.matcher.as_deref().filter(|m| !m.is_empty()) {
        hook["matcher"] = json!(m);
    }
    let file = json!({"version": "v1", "hooks": [hook]});
    let path = base.join(&name);
    write_json(&file, &path).map_err(|e| e.to_string())?;
    let rel = format!("{HEARTH_DIR}/{name}");
    if let Ok(data) = std::fs::read(&path) {
        HookTrust::load().trust(&rel, root, &hash(&data));
    }
    Ok(rel)
}

fn edit(file: &str, index: usize, root: &str, change: impl FnOnce(&mut Vec<Value>)) -> Result<(), String> {
    let path = hearth_core::paths::safe_relative(root, file).ok_or("Invalid hook file")?;
    let data = std::fs::read(&path).map_err(|e| e.to_string())?;
    let was_trusted = HookTrust::load().is_trusted(file, root, &hash(&data));
    let mut json: Value = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    let Some(hooks) = json.get_mut("hooks").and_then(Value::as_array_mut) else {
        return Err("Only hook files with a “hooks” list can be edited.".into());
    };
    if index >= hooks.len() {
        return Err("The hook no longer exists.".into());
    }
    change(hooks);
    write_json(&json, &path).map_err(|e| e.to_string())?;
    // Hearth's own edit keeps the trust the file had.
    if was_trusted {
        if let Ok(data) = std::fs::read(&path) {
            HookTrust::load().trust(file, root, &hash(&data));
        }
    }
    Ok(())
}

pub fn set_enabled(file: &str, index: usize, enabled: bool, root: &str) -> Result<(), String> {
    edit(file, index, root, |hooks| {
        if let Some(h) = hooks.get_mut(index).and_then(Value::as_object_mut) {
            h.insert("enabled".into(), json!(enabled));
        }
    })
}

pub fn delete(file: &str, index: usize, root: &str) -> Result<(), String> {
    let path = hearth_core::paths::safe_relative(root, file).ok_or("Invalid hook file")?;
    let data = std::fs::read(&path).map_err(|e| e.to_string())?;
    let json: Value = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    let count = json.get("hooks").and_then(Value::as_array).map(Vec::len).unwrap_or(1);
    if count <= 1 {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        HookTrust::load().revoke(file, root);
        return Ok(());
    }
    edit(file, index, root, |hooks| {
        hooks.remove(index);
    })
}

/// Which hook files (path → content hash) the user allowed. Stored in Hearth's support folder.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct HookTrust {
    #[serde(default)]
    files: BTreeMap<String, String>,
}

impl HookTrust {
    fn path() -> PathBuf {
        hearth_core::paths::support_dir().join("hook-trust.json")
    }
    pub fn load() -> Self {
        std::fs::read(Self::path()).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
    }
    fn save(&self) {
        let _ = std::fs::create_dir_all(hearth_core::paths::support_dir());
        if let Ok(d) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(Self::path(), d);
        }
    }
    fn key(file: &str, root: &str) -> String {
        hearth_core::paths::normalize(&Path::new(root).join(file)).to_string_lossy().into_owned()
    }
    pub fn is_trusted(&self, file: &str, root: &str, hash: &str) -> bool {
        self.files.get(&Self::key(file, root)).is_some_and(|h| h == hash)
    }
    pub fn trust(mut self, file: &str, root: &str, hash: &str) {
        self.files.insert(Self::key(file, root), hash.into());
        self.save();
    }
    pub fn revoke(mut self, file: &str, root: &str) {
        self.files.remove(&Self::key(file, root));
        self.save();
    }
}

/// The prompt sent to the agent for a hook.
pub fn prompt(hook: &AgentHook, files: &[String], base: &str) -> String {
    let mut s = format!("[Hook “{}”] {base}", hook.name);
    if !files.is_empty() {
        s.push_str(" — Files: ");
        s.push_str(&files.iter().take(20).map(|f| format!("`{f}`")).collect::<Vec<_>>().join(", "));
        if files.len() > 20 {
            s.push_str(&format!(" (+{})", files.len() - 20));
        }
    }
    one_line(&s)
}

pub fn failure_prompt(hook: &AgentHook, command: &str, exit: Option<i32>, output: &str, _files: &[String]) -> String {
    let tail: String = output.chars().rev().take(1500).collect::<Vec<_>>().into_iter().rev().collect();
    let code = exit.map(|c| c.to_string()).unwrap_or_else(|| "timeout".into());
    one_line(&format!(
        "[Hook “{}”] `{command}` failed after your last changes (exit {code}). Output: {tail} — Please fix the cause.",
        hook.name
    ))
}

/// Prompts are typed into a terminal: one line, no control characters.
pub fn one_line(s: &str) -> String {
    let mapped: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Paths agents touch all the time that never trigger hooks.
pub fn ignored(path: &str) -> bool {
    path.starts_with(".git/")
        || path.contains("/node_modules/")
        || path.starts_with("node_modules/")
        || path.starts_with("target/")
        || path.starts_with("build/")
        || path.starts_with(".build/")
        || path.starts_with("dist/")
        || path.ends_with(".DS_Store")
        || path.ends_with('~')
        || path.ends_with(".swp")
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookTemplate {
    pub id: &'static str,
    pub title: &'static str,
    pub trigger: HookTrigger,
    pub matcher: &'static str,
    pub is_command: bool,
    pub body: &'static str,
}

pub fn templates() -> Vec<HookTemplate> {
    vec![
        HookTemplate { id: "blank", title: "Empty hook", trigger: HookTrigger::FileSave, matcher: "", is_command: false, body: "" },
        HookTemplate {
            id: "tests",
            title: "Keep tests up to date",
            trigger: HookTrigger::FileSave,
            matcher: r"\.(swift|ts|tsx|js|py|go|kt|java|rs)$",
            is_command: false,
            body: "Check whether the tests still cover the changed behaviour of these files. Update or add tests and run them. Do not change the production code.",
        },
        HookTemplate {
            id: "docs",
            title: "Keep the documentation in sync",
            trigger: HookTrigger::FileSave,
            matcher: r"^(src|Sources|lib|crates)/",
            is_command: false,
            body: "Check whether these changes affect documented behaviour (README, docs/). If so, update the documentation briefly; otherwise do nothing.",
        },
        HookTemplate {
            id: "translations",
            title: "Complete translations",
            trigger: HookTrigger::FileSave,
            matcher: r"(\.strings|\.xcstrings|locales/.*\.json|\.po)$",
            is_command: false,
            body: "Make sure every language has the same keys as the changed translation files. Add missing translations and keep placeholders intact.",
        },
        HookTemplate {
            id: "review",
            title: "Review each turn",
            trigger: HookTrigger::Stop,
            matcher: "",
            is_command: false,
            body: "Review your last turn (git diff): look for bugs, missing tests, leftover debug output and unhandled errors. Fix what you find and say briefly what you changed, or that everything is fine.",
        },
        HookTemplate {
            id: "specSync",
            title: "Keep spec documents consistent",
            trigger: HookTrigger::FileSave,
            matcher: r"^\.hearth/specs/[^/]+/requirements\.md$",
            is_command: false,
            body: "These requirements changed. Check design.md and tasks.md of the same spec and update them so they still match; list what you changed.",
        },
        HookTemplate {
            id: "lint",
            title: "Run the linter (command)",
            trigger: HookTrigger::FileSave,
            matcher: r"\.(ts|tsx|js)$",
            is_command: true,
            body: "npx eslint --fix .",
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kiro_files() {
        let data = br#"{"version":"v1","hooks":[
            {"name":"T","trigger":"PostFileSave","matcher":"\\.ts$","action":{"type":"askAgent","prompt":"go"}},
            {"name":"L","trigger":"FileSave","action":{"type":"runCommand","command":"npm test","timeout":30}},
            {"name":"P","trigger":"PreToolUse","action":{"type":"agent","prompt":"x"}}]}"#;
        let hooks = parse(data, ".kiro/hooks/a.json").unwrap();
        assert_eq!(hooks[0].trigger, Some(HookTrigger::FileSave));
        assert!(hooks[0].matches("src/a.ts") && !hooks[0].matches("a.rs"));
        assert_eq!(hooks[1].action, HookAction::Command { command: "npm test".into(), timeout: Some(30) });
        assert!(!hooks[2].supported);
    }

    #[test]
    fn legacy_and_globs() {
        let data = br#"{"name":"Old","when":{"type":"fileEdited","patterns":["src/**/*.ts"]},"then":{"type":"askAgent","prompt":"p"}}"#;
        let h = &parse(data, "x.kiro.hook").unwrap()[0];
        assert!(h.matches("src/a/b.ts") && h.matches("src/b.ts") && !h.matches("lib/b.ts"));
    }

    #[test]
    fn prompts_are_one_line() {
        let h = &parse(br#"{"hooks":[{"name":"N","trigger":"Stop","action":{"prompt":"a\nb"}}]}"#, "f").unwrap()[0];
        assert_eq!(prompt(h, &["x.rs".into()], "do\nit"), "[Hook “N”] do it — Files: `x.rs`");
    }
}
