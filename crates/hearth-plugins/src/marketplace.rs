//! `marketplace.json`: the plugin catalog format Claude Code introduced and GitHub Copilot CLI
//! reads too. A marketplace is a Git repository (or a local folder) with the file in
//! `.claude-plugin/`, `.github/plugin/`, `.plugin/` or at its root.

use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Where the catalog file may be, most specific first.
pub const MANIFEST_PATHS: &[&str] =
    &[".claude-plugin/marketplace.json", ".github/plugin/marketplace.json", ".plugin/marketplace.json", "marketplace.json"];

/// The catalog file in `dir`, if any.
pub fn find_manifest(dir: &Path) -> Option<PathBuf> {
    MANIFEST_PATHS.iter().map(|p| dir.join(p)).find(|p| p.is_file())
}

/// Where a plugin's files come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PluginSource {
    /// A folder inside the marketplace itself (`"./plugins/x"`).
    Relative { path: String },
    /// A Git repository, optionally a folder in it, at a branch/tag and/or pinned commit.
    Git {
        url: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
        reference: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        sha: Option<String>,
    },
    /// npm packages, install commands and anything newer: listed, not installable.
    Unsupported { description: String },
}

impl PluginSource {
    pub fn parse(value: &Value, plugin_root: Option<&str>) -> PluginSource {
        let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned).filter(|x| !x.trim().is_empty());
        match value {
            Value::String(p) => {
                let path = match plugin_root {
                    Some(root) if !p.starts_with("./") && !p.starts_with("../") => {
                        format!("{}/{}", root.trim_end_matches('/'), p)
                    }
                    _ => p.clone(),
                };
                PluginSource::Relative { path }
            }
            Value::Object(_) => {
                let kind = s(value, "source").unwrap_or_default();
                let reference = s(value, "ref");
                let sha = s(value, "sha");
                let path = s(value, "path");
                match kind.as_str() {
                    "github" => match s(value, "repo") {
                        Some(repo) => PluginSource::Git { url: format!("https://github.com/{repo}.git"), path, reference, sha },
                        None => PluginSource::Unsupported { description: "github source without repo".into() },
                    },
                    "url" | "git" | "git-subdir" => match s(value, "url") {
                        Some(url) => PluginSource::Git { url, path, reference, sha },
                        None => PluginSource::Unsupported { description: format!("{kind} source without url") },
                    },
                    other => PluginSource::Unsupported { description: format!("source type “{other}”") },
                }
            }
            _ => PluginSource::Unsupported { description: "missing source".into() },
        }
    }

    pub fn supported(&self) -> bool {
        !matches!(self, PluginSource::Unsupported { .. })
    }

    /// The pinned commit, if any.
    pub fn sha(&self) -> Option<&str> {
        match self {
            PluginSource::Git { sha, .. } => sha.as_deref(),
            _ => None,
        }
    }
}

/// One plugin as a marketplace lists it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub display_name: Option<String>,
    pub description: String,
    pub version: Option<String>,
    pub author: Option<String>,
    pub category: Option<String>,
    pub tags: Vec<String>,
    pub homepage: Option<String>,
    pub source: PluginSource,
    /// Components the entry declares itself (`strict: false` plugins without a manifest).
    #[serde(skip)]
    pub inline: serde_json::Map<String, Value>,
}

/// A parsed `marketplace.json`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub name: String,
    pub description: Option<String>,
    pub owner: Option<String>,
    pub plugins: Vec<Entry>,
}

/// Manifest keys that declare components; copied from inline entries into the installed copy.
pub const COMPONENT_KEYS: &[&str] =
    &["commands", "agents", "skills", "hooks", "mcpServers", "lspServers", "outputStyles"];

fn author(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Object(o) => o.get("name").and_then(Value::as_str).map(str::to_owned),
        _ => None,
    }
}

pub fn valid_name(name: &str) -> bool {
    static RE: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$").unwrap());
    RE.is_match(name) && !name.contains("..")
}

pub fn parse(text: &str) -> Result<Catalog, String> {
    let root: Value = serde_json::from_str(text).map_err(|e| format!("marketplace.json: {e}"))?;
    let name = root.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    if !valid_name(&name) {
        return Err(format!("marketplace.json: invalid marketplace name “{name}”"));
    }
    let plugin_root = root.pointer("/metadata/pluginRoot").and_then(Value::as_str);
    let text_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    let mut plugins = vec![];
    for p in root.get("plugins").and_then(Value::as_array).into_iter().flatten() {
        let Some(name) = text_of(p, "name").filter(|n| valid_name(n)) else { continue };
        if plugins.iter().any(|e: &Entry| e.name == name) {
            continue;
        }
        let inline = COMPONENT_KEYS
            .iter()
            .filter_map(|k| p.get(*k).map(|v| (k.to_string(), v.clone())))
            .collect();
        plugins.push(Entry {
            name,
            display_name: text_of(p, "displayName"),
            description: text_of(p, "description").unwrap_or_default(),
            version: text_of(p, "version"),
            author: author(p.get("author")),
            category: text_of(p, "category"),
            tags: p
                .get("tags")
                .or(p.get("keywords"))
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).take(12).collect())
                .unwrap_or_default(),
            homepage: text_of(p, "homepage").or_else(|| text_of(p, "repository")).filter(|h| h.starts_with("https://")),
            source: PluginSource::parse(p.get("source").unwrap_or(&Value::Null), plugin_root),
            inline,
        });
    }
    Ok(Catalog {
        name,
        description: text_of(&root, "description").or_else(|| root.pointer("/metadata/description").and_then(Value::as_str).map(str::to_owned)),
        owner: author(root.get("owner")),
        plugins,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sources() {
        let c = parse(
            r#"{"name":"m","owner":{"name":"Acme"},"plugins":[
                {"name":"a","source":"./plugins/a","description":"A","category":"testing"},
                {"name":"b","source":{"source":"github","repo":"o/r","sha":"abc"}},
                {"name":"c","source":{"source":"git-subdir","url":"https://x/y.git","path":"p/c","ref":"v1"}},
                {"name":"d","source":{"source":"npm","package":"x"}},
                {"name":"../evil","source":"./x"},
                {"name":"e","source":"./e","strict":false,"commands":["./cmd.md"]}
            ]}"#,
        )
        .unwrap();
        assert_eq!(c.owner.as_deref(), Some("Acme"));
        assert_eq!(c.plugins.len(), 5);
        assert_eq!(c.plugins[0].source, PluginSource::Relative { path: "./plugins/a".into() });
        assert_eq!(
            c.plugins[1].source,
            PluginSource::Git { url: "https://github.com/o/r.git".into(), path: None, reference: None, sha: Some("abc".into()) }
        );
        assert!(matches!(&c.plugins[2].source, PluginSource::Git { path: Some(p), reference: Some(r), .. } if p == "p/c" && r == "v1"));
        assert!(!c.plugins[3].source.supported());
        assert!(c.plugins[4].inline.contains_key("commands"));
    }

    #[test]
    fn rejects_bad_marketplace_names() {
        assert!(parse(r#"{"name":"../x","plugins":[]}"#).is_err());
        assert!(parse(r#"{"plugins":[]}"#).is_err());
    }

    #[test]
    fn plugin_root_prefixes_bare_names() {
        let c = parse(r#"{"name":"m","metadata":{"pluginRoot":"./plugins"},"plugins":[{"name":"a","source":"a"}]}"#).unwrap();
        assert_eq!(c.plugins[0].source, PluginSource::Relative { path: "./plugins/a".into() });
    }
}
