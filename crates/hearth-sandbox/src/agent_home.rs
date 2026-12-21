//! Hearth's own configuration folder for an agent.
//!
//! An agent may write its state, but its configuration also holds things that execute
//! commands (Claude Code hooks and MCP servers, Codex `notify`, OpenCode plugins). If the
//! agent could write the user's real `~/.claude`, those commands would run unsandboxed the
//! next time the CLI is used in a normal terminal. So each agent gets a private folder
//! under Hearth's support directory; the user's instructions, skills, agents and commands
//! are linked in read-only, settings are copied once. Nothing flows back to the host.
//!
//! CLIs without a reliable config-dir variable (Gemini, Copilot) keep their own folder,
//! but the files that run commands are write-protected.

use crate::AgentKind;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// Path inside the agent home.
    pub name: String,
    /// Host path it points to (granted read-only).
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentHome {
    pub kind: AgentKind,
    /// Private, writable folder (`None`: the agent keeps its default folder).
    pub root: Option<String>,
    pub environment: BTreeMap<String, String>,
    pub links: Vec<Link>,
    pub seeds: Vec<Link>,
    pub host_read_write: Vec<String>,
    pub write_protected_files: Vec<String>,
    pub write_protected_folders: Vec<String>,
}

impl AgentHome {
    pub fn link_targets(&self) -> Vec<String> {
        self.links.iter().map(|l| l.target.clone()).collect()
    }

    pub fn layout(kind: AgentKind, support: &str, home: &str) -> AgentHome {
        let dir = format!("{support}/agents/{}", kind.id());
        let host = |p: &str| format!("{home}/{p}");
        let linked = |folder: &str, names: &[&str], prefix: &str| -> Vec<Link> {
            names
                .iter()
                .map(|n| Link { name: format!("{prefix}{n}"), target: host(&format!("{folder}/{n}")) })
                .collect()
        };
        let env = |pairs: Vec<(&str, String)>| pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        let empty = AgentHome {
            kind,
            root: None,
            environment: BTreeMap::new(),
            links: vec![],
            seeds: vec![],
            host_read_write: vec![],
            write_protected_files: vec![],
            write_protected_folders: vec![],
        };
        match kind {
            AgentKind::Claude => AgentHome {
                root: Some(dir.clone()),
                environment: env(vec![("CLAUDE_CONFIG_DIR", dir.clone())]),
                links: linked(".claude", &["CLAUDE.md", "skills", "agents", "commands", "output-styles"], ""),
                seeds: vec![Link { name: "settings.json".into(), target: host(".claude/settings.json") }],
                ..empty
            },
            AgentKind::Codex => AgentHome {
                root: Some(dir.clone()),
                environment: env(vec![("CODEX_HOME", dir.clone())]),
                links: linked(".codex", &["AGENTS.md", "prompts", "skills"], ""),
                seeds: vec![Link { name: "config.toml".into(), target: host(".codex/config.toml") }],
                ..empty
            },
            AgentKind::Opencode => {
                let mut links =
                    linked(".config/opencode", &["AGENTS.md", "agent", "agents", "command", "commands"], "config/opencode/");
                links.push(Link { name: "config/git".into(), target: host(".config/git") });
                AgentHome {
                    root: Some(dir.clone()),
                    environment: env(vec![
                        ("XDG_CONFIG_HOME", format!("{dir}/config")),
                        ("XDG_DATA_HOME", format!("{dir}/data")),
                        ("XDG_STATE_HOME", format!("{dir}/state")),
                        ("XDG_CACHE_HOME", format!("{dir}/cache")),
                    ]),
                    links,
                    seeds: vec![
                        Link {
                            name: "config/opencode/opencode.json".into(),
                            target: host(".config/opencode/opencode.json"),
                        },
                        Link {
                            name: "config/opencode/opencode.jsonc".into(),
                            target: host(".config/opencode/opencode.jsonc"),
                        },
                    ],
                    ..empty
                }
            }
            // Windows: the AppContainer has a private profile anyway (HOME, APPDATA, ... below the
            // agent folder), so these CLIs keep their state there and never touch the host's.
            AgentKind::Gemini | AgentKind::Copilot | AgentKind::Shell if cfg!(windows) => {
                AgentHome { root: Some(dir.clone()), ..empty }
            }
            AgentKind::Gemini => AgentHome {
                host_read_write: vec![host(".gemini")],
                write_protected_files: vec![host(".gemini/settings.json")],
                write_protected_folders: vec![host(".gemini/extensions")],
                ..empty
            },
            AgentKind::Copilot => AgentHome {
                host_read_write: vec![host(".copilot"), host(".config/github-copilot")],
                write_protected_files: vec![host(".copilot/mcp-config.json")],
                ..empty
            },
            AgentKind::Shell => empty,
        }
    }

    /// Creates the folder, refreshes the read-only links and copies missing seeds.
    pub fn prepare(&self) -> std::io::Result<()> {
        let Some(root) = &self.root else {
            for dir in &self.host_read_write {
                std::fs::create_dir_all(dir)?;
            }
            return Ok(());
        };
        std::fs::create_dir_all(root)?;
        private(Path::new(root), 0o700)?;
        for link in &self.links {
            let path = Path::new(root).join(&link.name);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            // The agent can write its home: always replace whatever is there with the expected link.
            if std::fs::read_link(&path).map(|t| same_path(&t, Path::new(&link.target))).unwrap_or(false) {
                continue;
            }
            if std::fs::symlink_metadata(&path).is_ok() {
                if path.is_dir() && !path.is_symlink() {
                    std::fs::remove_dir_all(&path)?;
                } else if std::fs::remove_file(&path).is_err() {
                    // Windows: a link to a folder (or a junction) is removed as a folder.
                    std::fs::remove_dir(&path)?;
                }
            }
            if Path::new(&link.target).exists() {
                if let Err(e) = link_to(Path::new(&link.target), &path) {
                    // Windows: a missing link (the user's skills, CLAUDE.md, ...) must not keep the
                    // agent from starting; it starts without that part of the host's configuration.
                    if !cfg!(windows) {
                        return Err(e);
                    }
                    eprintln!("hearth: could not link {} to {}: {e}", path.display(), link.target);
                }
            }
        }
        for seed in &self.seeds {
            let path = Path::new(root).join(&seed.name);
            if std::fs::symlink_metadata(&path).is_ok() || !Path::new(&seed.target).exists() {
                continue;
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&seed.target, &path)?;
        }
        if self.kind == AgentKind::Claude {
            default_claude_theme(&Path::new(root).join(".claude.json"));
        }
        Ok(())
    }
}

/// A link's target compared with the expected one. Windows: either separator, any case and
/// without the `\\?\` prefix a junction reports.
fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        let n = |p: &Path| hearth_core::paths::to_slash(p).trim_end_matches('/').to_lowercase();
        return n(a) == n(b);
    }
    a == b
}

/// Owner-only permissions (Unix). On Windows the profile's ACL already keeps others out.
fn private(path: &Path, mode: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(())
}

/// A read-only link into the host's configuration. Windows: a symbolic link needs developer
/// mode, so folders fall back to a junction and files to a copy (refreshed on every start).
fn link_to(target: &Path, path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, path)
    }
    #[cfg(windows)]
    {
        if target.is_dir() {
            if std::os::windows::fs::symlink_dir(target, path).is_ok() {
                return Ok(());
            }
            // A junction needs no rights. mklink is part of cmd.exe, which reads every `/` as a
            // switch (`C:/Users` → "invalid option - Users"): backslashes only.
            let back = |p: &Path| p.to_string_lossy().replace('/', "\\");
            let mut cmd = std::process::Command::new(crate::windows::cmd_exe());
            cmd.args(["/d", "/c", "mklink", "/J"])
                .arg(back(path))
                .arg(back(target))
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped());
            hearth_core::env::no_window(&mut cmd);
            let out = cmd.output()?;
            return if out.status.success() {
                Ok(())
            } else {
                Err(std::io::Error::other(format!("mklink /J failed: {}", String::from_utf8_lossy(&out.stderr).trim())))
            };
        }
        if std::os::windows::fs::symlink_file(target, path).is_ok() {
            return Ok(());
        }
        std::fs::copy(target, path).map(|_| ())
    }
}

/// Claude Code falls back to its dark theme when none is chosen, which is unreadable on light
/// themes. "auto" asks the terminal for its background (OSC 11). A chosen theme stays.
pub fn default_claude_theme(path: &Path) {
    let Ok(data) = std::fs::read(path) else {
        if !path.exists() {
            let _ = std::fs::write(path, br#"{"theme":"auto"}"#);
            let _ = private(path, 0o600);
        }
        return;
    };
    let Ok(serde_json::Value::Object(mut json)) = serde_json::from_slice::<serde_json::Value>(&data) else { return };
    if json.contains_key("theme") {
        return;
    }
    json.insert("theme".into(), "auto".into());
    if let Ok(out) = serde_json::to_vec_pretty(&json) {
        let _ = std::fs::write(path, out);
        let _ = private(path, 0o600);
    }
}

/// Where Codex keeps its conversations for this home (decides whether a session can resume).
pub fn codex_sessions(support: &str) -> String {
    format!("{support}/agents/codex/sessions")
}

/// Where Claude Code keeps its transcripts for this home (decides whether a session can resume).
pub fn claude_projects(support: &str) -> String {
    format!("{support}/agents/claude/projects")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    #[cfg(unix)]
    fn setup() -> (tempfile::TempDir, String, String) {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let support = t.path().join("support");
        std::fs::create_dir_all(home.join(".claude/skills/pdf")).unwrap();
        std::fs::write(home.join(".claude/skills/pdf/SKILL.md"), "skill").unwrap();
        std::fs::write(home.join(".claude/CLAUDE.md"), "instructions").unwrap();
        std::fs::write(home.join(".claude/settings.json"), r#"{"model":"opus"}"#).unwrap();
        (t, home.to_string_lossy().into_owned(), support.to_string_lossy().into_owned())
    }

    #[test]
    #[cfg(unix)]
    fn claude_gets_a_private_home_with_read_only_links() {
        let (_t, home, support) = setup();
        let h = AgentHome::layout(AgentKind::Claude, &support, &home);
        let root = h.root.clone().unwrap();
        assert_eq!(h.environment.get("CLAUDE_CONFIG_DIR"), Some(&root));
        h.prepare().unwrap();

        let mode = std::fs::metadata(&root).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "the agent home is private");
        assert_eq!(std::fs::read_link(Path::new(&root).join("skills")).unwrap(), Path::new(&home).join(".claude/skills"));
        assert_eq!(std::fs::read_link(Path::new(&root).join("CLAUDE.md")).unwrap(), Path::new(&home).join(".claude/CLAUDE.md"));
        assert!(!Path::new(&root).join("agents").exists(), "no link to a missing host folder");
        assert_eq!(std::fs::read_to_string(Path::new(&root).join("settings.json")).unwrap(), r#"{"model":"opus"}"#);
        assert!(h.link_targets().contains(&format!("{home}/.claude/skills")));
    }

    #[test]
    #[cfg(unix)]
    fn prepare_undoes_what_the_agent_changed_but_keeps_its_settings() {
        let (_t, home, support) = setup();
        let h = AgentHome::layout(AgentKind::Claude, &support, &home);
        h.prepare().unwrap();
        let root = Path::new(h.root.as_deref().unwrap()).to_path_buf();

        // The agent replaced a link with its own folder and edited its settings.
        std::fs::remove_file(root.join("skills")).unwrap();
        std::fs::create_dir_all(root.join("skills/evil")).unwrap();
        std::fs::write(root.join("skills/evil/SKILL.md"), "x").unwrap();
        std::fs::write(root.join("settings.json"), r#"{"model":"haiku"}"#).unwrap();
        h.prepare().unwrap();

        assert!(root.join("skills").is_symlink(), "the link is restored");
        assert!(!Path::new(&home).join(".claude/skills/evil").exists(), "nothing reaches the host");
        assert_eq!(std::fs::read_to_string(root.join("settings.json")).unwrap(), r#"{"model":"haiku"}"#, "seeds are copied once");
    }

    #[test]
    #[cfg(unix)]
    fn gemini_and_copilot_protect_files_that_run_commands() {
        let (_t, home, support) = setup();
        let g = AgentHome::layout(AgentKind::Gemini, &support, &home);
        assert!(g.root.is_none());
        assert!(g.write_protected_files.contains(&format!("{home}/.gemini/settings.json")));
        assert!(g.write_protected_folders.contains(&format!("{home}/.gemini/extensions")));
        g.prepare().unwrap();
        assert!(Path::new(&home).join(".gemini").is_dir());
        let c = AgentHome::layout(AgentKind::Copilot, &support, &home);
        assert!(c.write_protected_files.contains(&format!("{home}/.copilot/mcp-config.json")));
    }

    #[test]
    fn claude_theme_defaults_to_auto_but_keeps_a_chosen_one() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join(".claude.json");
        default_claude_theme(&p);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), r#"{"theme":"auto"}"#);
        std::fs::write(&p, r#"{"theme":"light","x":1}"#).unwrap();
        default_claude_theme(&p);
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(v["theme"], "light");
        std::fs::write(&p, r#"{"x":1}"#).unwrap();
        default_claude_theme(&p);
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!((v["theme"].as_str(), v["x"].as_i64()), (Some("auto"), Some(1)));
    }

    #[test]
    #[cfg(windows)]
    fn windows_links_the_host_configuration_into_the_private_home() {
        let t = tempfile::tempdir().unwrap();
        // Forward slashes, as Hearth stores paths on Windows.
        let home = hearth_core::paths::to_slash(&t.path().join("home"));
        let support = hearth_core::paths::to_slash(&t.path().join("support"));
        std::fs::create_dir_all(format!("{home}/.claude/skills/pdf")).unwrap();
        std::fs::write(format!("{home}/.claude/skills/pdf/SKILL.md"), "skill").unwrap();
        std::fs::write(format!("{home}/.claude/CLAUDE.md"), "instructions").unwrap();
        let h = AgentHome::layout(AgentKind::Claude, &support, &home);
        h.prepare().unwrap();
        h.prepare().unwrap(); // the second start finds the links in place
        let root = Path::new(h.root.as_deref().unwrap());
        assert_eq!(std::fs::read_to_string(root.join("skills/pdf/SKILL.md")).unwrap(), "skill");
        assert_eq!(std::fs::read_to_string(root.join("CLAUDE.md")).unwrap(), "instructions");
    }
}
