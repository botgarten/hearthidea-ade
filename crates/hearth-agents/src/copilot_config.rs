//! GitHub Copilot CLI settings, read and changed with `copilot config` in the sandbox (the
//! CLI checks keys and values itself). User settings live in ~/.copilot/settings.json, the
//! repository's in .github/copilot/settings.json (shared) and settings.local.json (personal).

use crate::host::run_to_end;
use hearth_core::{HearthError, HearthResult, paths};
use hearth_sandbox::{AgentKind, AgentLaunchRequest};
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    User,
    Repo,
    Local,
}

impl Scope {
    fn flag(self) -> Option<&'static str> {
        match self {
            Scope::User => None,
            Scope::Repo => Some("--repo"),
            Scope::Local => Some("--local"),
        }
    }
}

/// Dot-separated setting names, as `copilot help config` lists them.
pub fn valid_key(key: &str) -> bool {
    static RE: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| {
        regex::Regex::new(r"^[A-Za-z][A-Za-z0-9_-]*(\.[A-Za-z0-9_-]+){0,8}$").unwrap()
    });
    key.len() <= 200 && RE.is_match(key)
}

fn run(directory: &str, args: Vec<String>) -> HearthResult<String> {
    let run_id = format!("cfg-{}", uuid::Uuid::new_v4().simple());
    let launch = hearth_sandbox::manager::prepare_agent(AgentLaunchRequest {
        kind: AgentKind::Copilot,
        run_id: &run_id,
        directory,
        arguments: args,
        status_hooks: false,
        journal: false,
        dark_background: None,
        plugin_dirs: vec![],
        plugin_domains: vec![],
    });
    let result = launch.map(|l| run_to_end(&l, Duration::from_secs(30)));
    let _ = std::fs::remove_dir_all(paths::run_dir(&run_id));
    let (code, output) = result?;
    match code {
        Some(0) => Ok(output),
        None => Err(HearthError::invalid("Copilot CLI did not answer in time.")),
        Some(_) => {
            let msg = output
                .lines()
                .find_map(|l| l.trim().strip_prefix("Error:"))
                .map(str::trim)
                .unwrap_or(output.trim());
            Err(HearthError::invalid(if msg.is_empty() {
                "Copilot CLI could not change the setting."
            } else {
                msg
            }))
        }
    }
}

fn base(scope: Scope) -> Vec<String> {
    let mut a = vec!["config".to_string()];
    a.extend(scope.flag().map(String::from));
    a
}

/// The settings of one scope as JSON (nested objects, as in the file).
pub fn list(directory: &str, scope: Scope) -> HearthResult<Value> {
    let mut a = base(scope);
    a.extend(["--list".into(), "--json".into()]);
    let out = run(directory, a)?;
    // Only the JSON object: the sandbox may print a line before it.
    let json = out.find('{').map(|i| &out[i..]).unwrap_or("{}");
    serde_json::from_str(json.trim())
        .map_err(|e| HearthError::invalid(format!("Unexpected answer from Copilot CLI: {e}")))
}

/// Sets a value; for a list setting the value is added.
pub fn set(directory: &str, scope: Scope, key: &str, value: &str) -> HearthResult<()> {
    if !valid_key(key) {
        return Err(HearthError::invalid("Invalid setting name."));
    }
    let mut a = base(scope);
    a.push(key.into());
    if value.starts_with('-') {
        a.push("--".into());
    }
    a.push(value.into());
    run(directory, a).map(|_| ())
}

/// Removes a setting, or one item of a list setting.
pub fn remove(directory: &str, scope: Scope, key: &str, item: Option<&str>) -> HearthResult<()> {
    if !valid_key(key) {
        return Err(HearthError::invalid("Invalid setting name."));
    }
    let mut a = base(scope);
    a.extend(["--rm".into(), key.into()]);
    if let Some(v) = item {
        if v.starts_with('-') {
            a.push("--".into());
        }
        a.push(v.into());
    }
    run(directory, a).map(|_| ())
}

/// One setting from `copilot help config`.
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SettingHelp {
    pub key: String,
    pub description: String,
    /// Quoted values listed under the setting (e.g. the models).
    pub values: Vec<String>,
}

/// Every setting the installed CLI knows, with its description and listed values.
pub fn help(directory: &str) -> HearthResult<Vec<SettingHelp>> {
    Ok(parse_help(&run(directory, vec!["help".into(), "config".into()])?))
}

pub fn parse_help(text: &str) -> Vec<SettingHelp> {
    static KEY: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r"^  `([A-Za-z][A-Za-z0-9_.-]*)`: ?(.*)$").unwrap());
    static VALUE: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r#"^\s+- "([^"]+)"\s*$"#).unwrap());
    let mut out: Vec<SettingHelp> = vec![];
    for line in text.lines() {
        if let Some(c) = KEY.captures(line) {
            out.push(SettingHelp {
                key: c[1].to_string(),
                description: c[2].trim().to_string(),
                values: vec![],
            });
        } else if let Some(cur) = out.last_mut() {
            if let Some(c) = VALUE.captures(line) {
                cur.values.push(c[1].to_string());
            } else if line.starts_with("    ")
                && !line.trim_start().starts_with('-')
                && cur.values.is_empty()
                && cur.description.len() < 400
            {
                // Wrapped description lines.
                cur.description.push(' ');
                cur.description.push_str(line.trim());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert!(valid_key("footer.showQuota"));
        assert!(valid_key("sandbox.userPolicy.network.allowOutbound"));
        assert!(!valid_key("--list"));
        assert!(!valid_key("a..b"));
        assert!(!valid_key("a b"));
    }

    #[test]
    fn help_text() {
        let text = "Configuration Settings:\n\n  `askUser`: Let the agent ask clarifying questions through the ask_user question form. When off, it\n    can still ask in its replies.\n  `model`: AI model to use for Copilot CLI.\n    - \"claude-sonnet-5.5\"\n    - \"gpt-6.2-sol\"\n\n  `memory`: whether to enable agentic memory; defaults to `true`.\n    - Toggle with `/memory on|off`\n";
        let h = parse_help(text);
        assert_eq!(h.len(), 3);
        assert!(h[0].description.ends_with("can still ask in its replies."));
        assert_eq!(h[1].values, vec!["claude-sonnet-5.5", "gpt-6.2-sol"]);
        assert!(h[2].values.is_empty());
    }
}
