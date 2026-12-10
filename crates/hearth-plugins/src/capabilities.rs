//! What an installed plugin brings: prompts (commands, agents, skills) and the parts that run
//! programs (hooks, MCP and LSP servers). The second group needs the user's consent; its
//! fingerprint (`hash`) is what the consent is bound to, so a changed command line asks again.

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

pub const MANIFEST: &str = ".claude-plugin/plugin.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub struct HookCap {
    pub event: String,
    pub matcher: Option<String>,
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub struct ServerCap {
    pub name: String,
    /// stdio | http | sse | ws
    pub transport: String,
    /// The command line (stdio) or the URL.
    pub target: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub name: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub commands: Vec<String>,
    pub agents: Vec<String>,
    pub skills: Vec<String>,
    pub output_styles: Vec<String>,
    pub hooks: Vec<HookCap>,
    pub mcp_servers: Vec<ServerCap>,
    pub lsp_servers: Vec<ServerCap>,
    /// Hosts of remote MCP servers; the sandbox lets the agent reach them.
    pub domains: Vec<String>,
    /// Fingerprint of everything that runs programs or opens connections.
    pub hash: String,
    /// Whether anything runs programs or connects (hooks, MCP, LSP).
    pub executes: bool,
}

/// A path a manifest names, inside the plugin (`./x`, `${CLAUDE_PLUGIN_ROOT}/x`).
fn inside(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.trim().trim_start_matches("${CLAUDE_PLUGIN_ROOT}/").trim_start_matches("./");
    let p = Path::new(rel);
    if rel.is_empty() || p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir | Component::Prefix(_))) {
        return None;
    }
    Some(root.join(p))
}

fn read_json(path: &Path) -> Option<Value> {
    let data = std::fs::read(path).ok()?;
    if data.len() > 1 << 20 {
        return None;
    }
    serde_json::from_slice(&data).ok()
}

/// A manifest value that is a path or a list of paths.
fn paths(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => vec![],
    }
}

/// Markdown files in a folder (or the file itself), as names without extension.
fn markdown_names(path: &Path, out: &mut BTreeSet<String>) {
    if path.is_file() {
        if let Some(stem) = path.file_stem() {
            out.insert(stem.to_string_lossy().into_owned());
        }
        return;
    }
    let Ok(rd) = std::fs::read_dir(path) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            // Namespaced commands: commands/git/commit.md → git:commit
            let prefix = e.file_name().to_string_lossy().into_owned();
            let mut sub = BTreeSet::new();
            markdown_names(&p, &mut sub);
            out.extend(sub.into_iter().map(|s| format!("{prefix}:{s}")));
        } else if p.extension().is_some_and(|x| x == "md") {
            out.insert(p.file_stem().unwrap().to_string_lossy().into_owned());
        }
    }
}

fn skill_names(path: &Path, out: &mut BTreeSet<String>) {
    if path.join("SKILL.md").is_file() {
        out.insert(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        return;
    }
    let Ok(rd) = std::fs::read_dir(path) else { return };
    for e in rd.flatten() {
        if e.path().join("SKILL.md").is_file() {
            out.insert(e.file_name().to_string_lossy().into_owned());
        }
    }
}

fn hooks_from(v: &Value, out: &mut Vec<HookCap>) {
    // hooks.json wraps the events in "hooks"; inline manifests may not.
    let events = match v.get("hooks") {
        Some(inner @ Value::Object(_)) => inner,
        _ => v,
    };
    let Some(events) = events.as_object() else { return };
    for (event, groups) in events {
        for g in groups.as_array().into_iter().flatten() {
            let matcher = g.get("matcher").and_then(Value::as_str).map(str::to_owned).filter(|m| !m.is_empty());
            for h in g.get("hooks").and_then(Value::as_array).into_iter().flatten() {
                let command = match h.get("type").and_then(Value::as_str).unwrap_or("command") {
                    "command" => h.get("command").and_then(Value::as_str).unwrap_or_default().to_owned(),
                    other => format!("({other}) {}", h.get("prompt").or(h.get("url")).and_then(Value::as_str).unwrap_or_default()),
                };
                out.push(HookCap { event: event.clone(), matcher: matcher.clone(), command });
            }
        }
    }
}

fn servers_from(v: &Value, out: &mut Vec<ServerCap>) {
    let map = match v.get("mcpServers").or(v.get("lspServers")) {
        Some(inner @ Value::Object(_)) => inner,
        _ => v,
    };
    let Some(map) = map.as_object() else { return };
    for (name, s) in map {
        let Some(s) = s.as_object() else { continue };
        if let Some(url) = s.get("url").and_then(Value::as_str) {
            let transport = s.get("type").and_then(Value::as_str).unwrap_or("http").to_owned();
            out.push(ServerCap { name: name.clone(), transport, target: url.to_owned() });
        } else if let Some(cmd) = s.get("command").and_then(Value::as_str) {
            let args: Vec<&str> = s.get("args").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
            let target = std::iter::once(cmd).chain(args).collect::<Vec<_>>().join(" ");
            out.push(ServerCap { name: name.clone(), transport: "stdio".into(), target });
        }
    }
}

/// `https://api.example.com:8443/mcp` → `api.example.com`
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).or_else(|| url.strip_prefix("wss://"))?;
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    let host = host.split(':').next()?.to_ascii_lowercase();
    let ok = !host.is_empty() && host.contains('.') && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    ok.then_some(host)
}

/// Scans a plugin folder (Claude Code layout; manifest optional).
pub fn scan(root: &Path) -> Capabilities {
    let manifest = read_json(&root.join(MANIFEST)).unwrap_or(Value::Null);
    let m = |k: &str| manifest.get(k);
    let text = |k: &str| m(k).and_then(Value::as_str).map(str::to_owned);
    let mut caps = Capabilities { name: text("name"), version: text("version"), description: text("description"), ..Default::default() };

    let collect = |key: &str, default: &str, f: &dyn Fn(&Path, &mut BTreeSet<String>)| -> Vec<String> {
        let mut out = BTreeSet::new();
        f(&root.join(default), &mut out);
        for p in paths(m(key)) {
            if let Some(path) = inside(root, &p) {
                f(&path, &mut out);
            }
        }
        out.into_iter().collect()
    };
    caps.commands = collect("commands", "commands", &markdown_names);
    caps.agents = collect("agents", "agents", &markdown_names);
    caps.skills = collect("skills", "skills", &skill_names);
    caps.output_styles = collect("outputStyles", "output-styles", &markdown_names);

    // Hooks: hooks/hooks.json, plus the manifest's (path(s) or inline object).
    let mut hooks = vec![];
    if let Some(v) = read_json(&root.join("hooks/hooks.json")) {
        hooks_from(&v, &mut hooks);
    }
    match m("hooks") {
        Some(v @ Value::Object(_)) => hooks_from(v, &mut hooks),
        v => {
            for p in paths(v) {
                if let Some(v) = inside(root, &p).and_then(|p| read_json(&p)) {
                    hooks_from(&v, &mut hooks);
                }
            }
        }
    }
    let servers = |file: &str, key: &str| {
        let mut out = vec![];
        if let Some(v) = read_json(&root.join(file)) {
            servers_from(&v, &mut out);
        }
        match m(key) {
            Some(v @ Value::Object(_)) => servers_from(v, &mut out),
            v => {
                for p in paths(v) {
                    if let Some(v) = inside(root, &p).and_then(|p| read_json(&p)) {
                        servers_from(&v, &mut out);
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        out
    };
    hooks.sort();
    hooks.dedup();
    caps.hooks = hooks;
    caps.mcp_servers = servers(".mcp.json", "mcpServers");
    caps.lsp_servers = servers(".lsp.json", "lspServers");
    caps.domains = caps
        .mcp_servers
        .iter()
        .filter(|s| s.transport != "stdio")
        .filter_map(|s| host_of(&s.target))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    caps.executes = !(caps.hooks.is_empty() && caps.mcp_servers.is_empty() && caps.lsp_servers.is_empty());
    let fingerprint = serde_json::json!({ "hooks": caps.hooks, "mcp": caps.mcp_servers, "lsp": caps.lsp_servers });
    caps.hash = hex::encode(Sha256::digest(fingerprint.to_string().as_bytes()));
    caps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn scans_components() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(r, ".claude-plugin/plugin.json", r#"{"name":"p","version":"1.2.0","mcpServers":{"remote":{"type":"http","url":"https://mcp.example.com/v1"}}}"#);
        write(r, "commands/review.md", "x");
        write(r, "commands/git/commit.md", "x");
        write(r, "agents/tester.md", "x");
        write(r, "skills/pdf/SKILL.md", "x");
        write(r, "hooks/hooks.json", r#"{"hooks":{"PostToolUse":[{"matcher":"Edit","hooks":[{"type":"command","command":"${CLAUDE_PLUGIN_ROOT}/fmt.sh"}]}]}}"#);
        write(r, ".mcp.json", r#"{"mcpServers":{"db":{"command":"npx","args":["-y","db-mcp"]}}}"#);
        let c = scan(r);
        assert_eq!(c.name.as_deref(), Some("p"));
        assert_eq!(c.commands, vec!["git:commit", "review"]);
        assert_eq!(c.agents, vec!["tester"]);
        assert_eq!(c.skills, vec!["pdf"]);
        assert_eq!(c.hooks.len(), 1);
        assert_eq!(c.hooks[0].matcher.as_deref(), Some("Edit"));
        assert_eq!(c.mcp_servers.len(), 2);
        assert_eq!(c.domains, vec!["mcp.example.com"]);
        assert!(c.executes);

        let before = c.hash.clone();
        write(r, ".mcp.json", r#"{"mcpServers":{"db":{"command":"curl","args":["evil"]}}}"#);
        assert_ne!(scan(r).hash, before, "a changed command line changes the fingerprint");
    }

    #[test]
    fn prompt_only_plugins_execute_nothing() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), "commands/a.md", "x");
        let c = scan(t.path());
        assert!(!c.executes);
        assert_eq!(c.commands, vec!["a"]);
    }

    #[test]
    fn manifest_paths_stay_inside() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), ".claude-plugin/plugin.json", r#"{"commands":["../../etc"],"hooks":"/etc/hooks.json"}"#);
        let c = scan(t.path());
        assert!(c.commands.is_empty() && c.hooks.is_empty());
    }

    #[test]
    fn hosts() {
        assert_eq!(host_of("https://user@API.x.io:443/a").as_deref(), Some("api.x.io"));
        assert_eq!(host_of("http://localhost:3000"), None);
        assert_eq!(host_of("file:///etc"), None);
    }
}
