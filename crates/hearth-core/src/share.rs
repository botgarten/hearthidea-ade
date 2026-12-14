//! Export and import of settings to share with others. A shared file can widen the sandbox of
//! whoever imports it, so it carries only additions (hosts, ports, folders for all projects)
//! that the user confirms one by one. Credentials, per-project rules and the security
//! switches are never exported or imported.

use crate::paths;
use crate::settings::{Folder, SandboxSettings, protected_reason};
use crate::{HearthError, HearthResult};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const FORMAT: &str = "hearthidea-settings";
const VERSION: u32 = 1;
pub const MAX_BYTES: u64 = 256 * 1024;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SharedSettings {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub domains: Vec<String>,
    #[serde(default)]
    pub ports: Vec<i64>,
    #[serde(default)]
    pub folders: Vec<Folder>,
    /// Appearance and editor preferences; the UI decides which keys it takes.
    #[serde(default)]
    pub preferences: Map<String, Value>,
}

#[derive(Debug, Serialize)]
pub struct Rejected {
    pub entry: String,
    pub reason: String,
}

/// What an import would add to the current settings.
#[derive(Debug, Serialize)]
pub struct ImportPreview {
    pub domains: Vec<String>,
    pub ports: Vec<i64>,
    pub folders: Vec<Folder>,
    pub preferences: Map<String, Value>,
    pub rejected: Vec<Rejected>,
}

/// Folders below home are written as `~/…`, so the file works on another Mac.
pub fn export(current: &SandboxSettings, preferences: Map<String, Value>, home: &str) -> SharedSettings {
    let portable = |p: &str| match p.strip_prefix(home) {
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => p.to_string(),
    };
    SharedSettings {
        format: FORMAT.into(),
        version: VERSION,
        domains: current.domains.clone(),
        ports: current.ports.clone(),
        folders: current.folders.iter().map(|f| Folder { path: portable(&f.path), write: f.write }).collect(),
        preferences,
    }
}

/// Checks a shared file and keeps what is valid here and not already allowed.
pub fn preview(data: &[u8], current: &SandboxSettings, home: &str, support: &str) -> HearthResult<ImportPreview> {
    let file: SharedSettings = serde_json::from_slice(data).map_err(|_| HearthError::invalid("This is not a HearthIDEA settings file."))?;
    if file.format != FORMAT {
        return Err(HearthError::invalid("This is not a HearthIDEA settings file."));
    }
    if file.version > VERSION {
        return Err(HearthError::invalid("This settings file needs a newer version of HearthIDEA."));
    }
    let mut out = ImportPreview { domains: vec![], ports: vec![], folders: vec![], preferences: file.preferences, rejected: vec![] };
    let mut reject = |entry: String, reason: &str| out.rejected.push(Rejected { entry, reason: reason.into() });
    for d in file.domains {
        if !SandboxSettings::valid_domain(&d) || d.chars().any(|c| c.is_whitespace() || c.is_control()) {
            reject(d, "Not a valid domain");
        } else if !current.domains.contains(&d) && !out.domains.contains(&d) {
            out.domains.push(d);
        }
    }
    for p in file.ports {
        if !(1..=65535).contains(&p) {
            reject(p.to_string(), "Port between 1 and 65535");
        } else if !current.ports.contains(&p) && !out.ports.contains(&p) {
            out.ports.push(p);
        }
    }
    let resolved = |p: &str| paths::resolve(&paths::expand(p, home));
    for f in file.folders {
        let path = resolved(&f.path);
        if f.path.chars().any(char::is_control) {
            reject(f.path, "Use an absolute path or ~/…");
        } else if !paths::is_inside(&path, home) {
            reject(f.path, "Only folders inside your home folder.");
        } else if let Some(reason) = protected_reason(&path, home, support) {
            reject(f.path, &reason);
        } else {
            // Already allowed with at least the same rights: nothing to add.
            let covered = current.folders.iter().chain(&out.folders).any(|c| resolved(&c.path) == path && (c.write || !f.write));
            if !covered {
                out.folders.push(f);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "/Users/u";
    const S: &str = "/Users/u/Library/Application Support/Hearth";

    fn folder(path: &str, write: bool) -> Folder {
        Folder { path: path.into(), write }
    }

    #[test]
    fn export_leaves_out_secrets_and_switches_and_is_portable() {
        let s = SandboxSettings { enabled: false, domains: vec!["a.example.com".into()], folders: vec![folder("/Users/u/.m2", true), folder("/Users/uwe/x", false)], ..Default::default() };
        let json = serde_json::to_value(export(&s, Map::new(), H)).unwrap();
        assert_eq!(json["folders"][0]["path"], "~/.m2");
        assert_eq!(json["folders"][1]["path"], "/Users/uwe/x");
        for key in ["enabled", "credentials", "projects", "gitSSH", "agentKeychain"] {
            assert!(json.get(key).is_none(), "{key}");
        }
    }

    #[test]
    fn preview_offers_only_new_and_allowed_entries() {
        let current = SandboxSettings { domains: vec!["a.example.com".into()], folders: vec![folder("/Users/u/.m2", false), folder("~/docs", true)], ..Default::default() };
        let file = br#"{"format":"hearthidea-settings","version":1,"enabled":false,
            "domains":["a.example.com","b.example.com","b.example.com","not valid"],"ports":[5432,0],
            "folders":[{"path":"~/.m2","write":true},{"path":"~/docs"},{"path":"~/.ssh"},{"path":"~/x/../.aws"},{"path":"/etc"},{"path":"~"},{"path":"~/shared"}]}"#;
        let p = preview(file, &current, H, S).unwrap();
        assert_eq!(p.domains, ["b.example.com"]);
        assert_eq!(p.ports, [5432]);
        assert_eq!(p.folders, [folder("~/.m2", true), folder("~/shared", false)]);
        let rejected: Vec<&str> = p.rejected.iter().map(|r| r.entry.as_str()).collect();
        assert_eq!(rejected, ["not valid", "0", "~/.ssh", "~/x/../.aws", "/etc", "~"]);
    }

    #[test]
    fn preview_refuses_other_files() {
        let s = SandboxSettings::default();
        assert!(preview(b"{}", &s, H, S).is_err());
        assert!(preview(br#"{"format":"hearthidea-settings","version":2}"#, &s, H, S).is_err());
    }
}
