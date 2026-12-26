//! The single source of every sandbox right. A purpose plus a context gives a policy; the
//! policy gives nono's profile JSON. Pure (no file access), so it is covered by golden tests.

use crate::{AgentHome, AgentKind};
use hearth_core::settings::{CredentialMode, SandboxSettings};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// What a sandbox is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", content = "agent", rename_all = "camelCase")]
pub enum SandboxPurpose {
    /// An agent session (or its login).
    Agent(AgentKind),
    /// Build & Deployment tasks and services.
    Build,
    /// Git fetch/clone/push: may read SSH keys, use the keychain and reach the remote over SSH.
    GitNetwork,
    /// Local Git writes and fast-forward: no keys, no keychain.
    GitLocal,
}

impl SandboxPurpose {
    pub fn is_agent(self) -> bool {
        matches!(self, Self::Agent(_))
    }
    pub fn kind(self) -> AgentKind {
        match self {
            Self::Agent(k) => k,
            _ => AgentKind::Shell,
        }
    }
    fn slug(self) -> String {
        match self {
            Self::Agent(k) => k.id().into(),
            Self::Build => "build".into(),
            Self::GitNetwork => "git-network".into(),
            Self::GitLocal => "git-local".into(),
        }
    }
    fn title(self) -> String {
        match self {
            Self::Agent(k) => k.display_name().into(),
            Self::Build => "Build & Deployment".into(),
            Self::GitNetwork => "Git (network)".into(),
            Self::GitLocal => "Git (local)".into(),
        }
    }
}

/// Everything that varies between machines and runs, kept out of the policy itself so the
/// same inputs always give the same profile.
#[derive(Debug, Clone, PartialEq)]
pub struct SandboxContext {
    pub home: String,
    pub support: String,
    pub run_directory: String,
    pub workdir: Option<String>,
    pub settings: SandboxSettings,
    /// Script files referenced by the agent's own hooks (read-only).
    pub hook_scripts: Vec<String>,
    /// Hosts of the repository's remotes (Git network only).
    pub git_hosts: Vec<String>,
    pub extra_domains: Vec<String>,
    pub extra_ports: Vec<i64>,
    /// Folders the process may read on top (agent plugins installed by Hearth).
    pub extra_read: Vec<String>,
    /// Set when the workdir is one of HIDE's worktrees: its Git data is in the main repository.
    pub worktree: Option<crate::worktrees::Worktree>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SandboxPolicy {
    pub read_write: Vec<String>,
    pub read: Vec<String>,
    pub read_write_files: Vec<String>,
    pub read_files: Vec<String>,
    pub bypass_protection: Vec<String>,
    pub groups: Vec<String>,
    pub domains: Vec<String>,
    pub open_ports: Vec<i64>,
    pub env_credentials: BTreeMap<String, String>,
    pub credential_routes: BTreeMap<String, BTreeMap<String, String>>,
    pub open_url_origins: Vec<String>,
    pub allow_localhost_urls: bool,
    pub environment: BTreeMap<String, String>,
    pub seatbelt_rules: Vec<String>,
    /// Folders the process may read but not write (macOS: Seatbelt rules; Windows: read-only islands).
    pub write_protected_folders: Vec<String>,
    pub name: String,
    pub description: String,
}

/// Toolchains every sandbox may use to build and test the project (read-only grants).
pub const RUNTIME_GROUPS: [&str; 9] = [
    "node_runtime",
    "bun_runtime",
    "python_runtime",
    "go_runtime",
    "go_runtime_macos",
    "rust_runtime",
    "java_runtime",
    "git_config",
    "user_caches_macos",
];

fn unique(values: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    values.into_iter().filter(|v| !v.is_empty() && seen.insert(v.clone())).collect()
}

/// A Seatbelt string literal.
pub fn sb_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

impl SandboxPolicy {
    pub fn make(purpose: SandboxPurpose, c: &SandboxContext) -> SandboxPolicy {
        let kind = purpose.kind();
        let spec = kind.sandbox();
        let agent_home = AgentHome::layout(kind, &c.support, &c.home);
        let keychains = format!("{}/Library/Keychains", c.home);
        let mut p = SandboxPolicy {
            name: format!("hearth-{}", purpose.slug()),
            description: format!("HIDE: {} (generated, do not edit)", purpose.title()),
            ..Default::default()
        };
        p.groups = RUNTIME_GROUPS.iter().chain(spec.groups.iter()).map(|s| s.to_string()).collect();

        // Files: the run folder, the agent's private home (or its own folder), read-only links.
        p.read_write = vec![c.run_directory.clone()];
        if let Some(root) = &agent_home.root {
            p.read_write.push(root.clone());
        }
        p.read_write.extend(agent_home.host_read_write.iter().cloned());
        p.read.extend(agent_home.link_targets());
        p.read.extend(c.extra_read.iter().cloned());
        if purpose == SandboxPurpose::Agent(AgentKind::Codex) {
            // OpenAI's installer puts the program itself here (login and history stay blocked).
            p.read.push(format!("{}/.codex/packages", c.home));
        }
        if spec.keychain && c.settings.agent_keychain {
            p.read_write.push(keychains.clone());
            p.bypass_protection.push(keychains.clone());
        }
        let mut folders = c.settings.folders.clone();
        if let Some(dir) = &c.workdir {
            if let Some(project) = c.settings.project(dir) {
                folders.extend(project.folders.iter().cloned());
            }
        }
        for f in folders {
            if SandboxSettings::valid_folder(&f.path, &c.home, &c.support).is_none() {
                let path = hearth_core::paths::expand(&f.path, &c.home);
                if f.write { p.read_write.push(path) } else { p.read.push(path) }
            }
        }
        p.read_files = c.hook_scripts.clone();

        if let Some(w) = &c.worktree {
            let git = w.git_dir();
            if matches!(purpose, SandboxPurpose::GitLocal | SandboxPurpose::GitNetwork) {
                // Hearth's own fixed commands, without hooks (a push also records the upstream).
                p.read_write.push(git);
            } else {
                // Enough to commit on the branch; config and hooks stay read-only.
                p.read.push(git.clone());
                p.read_write.extend(["objects", "refs", "logs"].map(|d| format!("{git}/{d}")));
                p.read_write.push(format!("{git}/worktrees/{}", w.admin));
            }
        }

        if purpose == SandboxPurpose::GitNetwork {
            if c.settings.git_ssh {
                let ssh = format!("{}/.ssh", c.home);
                p.read.push(ssh.clone());
                p.bypass_protection.push(ssh.clone());
                p.read_write_files.push(format!("{ssh}/known_hosts"));
                p.seatbelt_rules.push(r#"(allow network-outbound (remote tcp "*:22"))"#.into());
            }
            if !p.read_write.contains(&keychains) {
                p.read_write.push(keychains.clone());
            }
            if !p.bypass_protection.contains(&keychains) {
                p.bypass_protection.push(keychains.clone());
            }
        }

        // Network: nono's developer profile, the agent's API hosts, the user's additions.
        p.domains = spec.domains.iter().map(|s| s.to_string()).collect();
        p.domains.extend(c.extra_domains.iter().cloned());
        p.domains.extend(c.settings.domains.iter().filter(|d| SandboxSettings::valid_domain(d)).cloned());
        if purpose == SandboxPurpose::GitNetwork {
            p.domains.extend(c.git_hosts.iter().cloned());
        }
        let ports: BTreeSet<i64> = spec
            .open_ports
            .iter()
            .chain(c.extra_ports.iter())
            .chain(c.settings.ports.iter().filter(|p| (1..=65535).contains(*p)))
            .copied()
            .collect();
        p.open_ports = ports.into_iter().collect();

        // Credentials: proxy routes (the sandbox only sees a placeholder) or plain env.
        for cred in c.settings.credentials.iter().filter(|c| c.enabled) {
            if !hearth_core::settings::Credential::valid_name(&cred.name) {
                continue;
            }
            match cred.mode {
                CredentialMode::Env => {
                    p.env_credentials.insert(cred.keychain_account(), cred.name.clone());
                }
                CredentialMode::Proxy => {
                    if !cred.upstream.starts_with("https://") {
                        continue;
                    }
                    let mut route = BTreeMap::new();
                    route.insert("upstream".into(), cred.upstream.clone());
                    route.insert("credential_key".into(), cred.keychain_account());
                    route.insert("env_var".into(), cred.name.clone());
                    if cred.basic {
                        // The sandbox sends the placeholder as the password, nono swaps in `user:token`.
                        route.insert("inject_mode".into(), "basic_auth".into());
                    } else {
                        route.insert("inject_mode".into(), "header".into());
                        route.insert(
                            "inject_header".into(),
                            if cred.header.is_empty() { "Authorization".into() } else { cred.header.clone() },
                        );
                        route.insert(
                            "credential_format".into(),
                            if cred.format.contains("{}") { cred.format.clone() } else { "{}".into() },
                        );
                    }
                    p.credential_routes.insert(cred.route_name(), route);
                }
            }
        }

        p.open_url_origins = spec.open_url_origins.iter().map(|s| s.to_string()).collect();
        p.allow_localhost_urls = spec.allow_localhost;
        p.environment = spec.environment.clone();
        p.environment.extend(agent_home.environment.clone());

        // Build & Deployment only: dev servers talk to helpers on random localhost ports.
        if purpose == SandboxPurpose::Build {
            p.seatbelt_rules.push(r#"(allow network-outbound (remote tcp "localhost:*"))"#.into());
        }

        // Build tools write into a private cache and still reuse what the host downloaded.
        if purpose == SandboxPurpose::Build || purpose.is_agent() {
            p.read.extend([
                format!("{}/Library/Java/JavaVirtualMachines", c.home),
                format!("{}/.sdkman/candidates", c.home),
                format!("{}/.gradle/caches", c.home),
            ]);
            if cfg!(windows) {
                // No macOS cache group: the private build cache is granted directly.
                p.read_write.push(hearth_core::paths::to_slash(&hearth_core::paths::cache_dir()));
                p.read.extend([format!("{}/.m2/repository", c.home), format!("{}/.jdks", c.home)]);
            }
            for (k, v) in build_tool_environment(&c.home) {
                p.environment.entry(k).or_insert(v);
            }
        }

        // Write protection: files on the host that run commands outside the sandbox.
        let mut protected_folders = agent_home.write_protected_folders.clone();
        if let Some(dir) = &c.workdir {
            protected_folders.push(format!("{dir}/.git/hooks"));
        }
        if let Some(w) = &c.worktree {
            protected_folders.push(format!("{}/hooks", w.git_dir()));
        }
        for f in &agent_home.write_protected_files {
            p.seatbelt_rules.push(format!("(deny file-write* (literal {}))", sb_string(f)));
        }
        for f in &protected_folders {
            p.seatbelt_rules.push(format!("(deny file-write* (literal {}))", sb_string(f)));
            p.seatbelt_rules.push(format!("(deny file-write* (subpath {}))", sb_string(f)));
        }
        p.write_protected_folders = protected_folders;

        p.read_write = unique(p.read_write);
        p.read = unique(p.read);
        let mut bypass = unique(p.bypass_protection);
        bypass.sort();
        p.bypass_protection = bypass;
        p
    }

    /// nono's profile JSON.
    pub fn profile(&self) -> Value {
        let mut filesystem = Map::new();
        filesystem.insert("allow".into(), json!(self.read_write));
        if !self.read.is_empty() {
            filesystem.insert("read".into(), json!(self.read));
        }
        if !self.read_write_files.is_empty() {
            filesystem.insert("allow_file".into(), json!(self.read_write_files));
        }
        if !self.read_files.is_empty() {
            filesystem.insert("read_file".into(), json!(self.read_files));
        }
        if !self.bypass_protection.is_empty() {
            filesystem.insert("bypass_protection".into(), json!(self.bypass_protection));
        }
        let mut network = Map::new();
        network.insert("network_profile".into(), json!("developer"));
        if !self.domains.is_empty() {
            network.insert("allow_domain".into(), json!(self.domains));
        }
        if !self.open_ports.is_empty() {
            network.insert("open_port".into(), json!(self.open_ports));
        }
        if !self.credential_routes.is_empty() {
            network.insert("credentials".into(), json!(self.credential_routes.keys().collect::<Vec<_>>()));
            network.insert("custom_credentials".into(), json!(self.credential_routes));
        }
        let mut profile = Map::new();
        profile.insert("extends".into(), json!("default"));
        profile.insert("meta".into(), json!({"name": self.name, "description": self.description}));
        profile.insert("groups".into(), json!({"include": self.groups}));
        profile.insert("workdir".into(), json!({"access": "readwrite"}));
        profile.insert("filesystem".into(), Value::Object(filesystem));
        profile.insert("network".into(), Value::Object(network));
        if !self.env_credentials.is_empty() {
            profile.insert("env_credentials".into(), json!(self.env_credentials));
        }
        if !self.open_url_origins.is_empty() || self.allow_localhost_urls {
            profile.insert(
                "open_urls".into(),
                json!({"allow_origins": self.open_url_origins, "allow_localhost": self.allow_localhost_urls}),
            );
        }
        if !self.environment.is_empty() {
            profile.insert("environment".into(), json!({"set_vars": self.environment}));
        }
        if !self.seatbelt_rules.is_empty() {
            profile.insert("unsafe_macos_seatbelt_rules".into(), json!(self.seatbelt_rules));
        }
        Value::Object(profile)
    }

    pub fn profile_json(&self) -> String {
        serde_json::to_string_pretty(&self.profile()).unwrap_or_default()
    }

    /// `--credential` flags that activate the profile's proxy routes.
    pub fn credential_flags(&self) -> Vec<String> {
        self.credential_routes.keys().flat_map(|k| ["--credential".to_string(), k.clone()]).collect()
    }
}

/// Private caches for build tools under ~/Library/Caches (writable via user_caches_macos).
pub fn build_tool_environment(home: &str) -> BTreeMap<String, String> {
    let cache = if cfg!(windows) { hearth_core::paths::to_slash(&hearth_core::paths::cache_dir()) } else { format!("{home}/Library/Caches/Hearth") };
    BTreeMap::from([
        ("JAVA_TOOL_OPTIONS".into(), format!("-Duser.home={cache}/home")),
        (
            "MAVEN_ARGS".into(),
            format!("-Dmaven.repo.local={cache}/m2/repository -Dmaven.repo.local.tail={home}/.m2/repository"),
        ),
        ("GRADLE_USER_HOME".into(), format!("{cache}/gradle")),
        ("GRADLE_RO_DEP_CACHE".into(), format!("{home}/.gradle/caches")),
        ("npm_config_cache".into(), format!("{cache}/npm")),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use hearth_core::settings::Credential;

    fn ctx() -> SandboxContext {
        SandboxContext {
            home: "/Users/u".into(),
            support: "/Users/u/Library/Application Support/Hearth".into(),
            run_directory: "/Users/u/Library/Application Support/Hearth/runs/r1".into(),
            workdir: Some("/Users/u/p".into()),
            settings: SandboxSettings::default(),
            hook_scripts: vec![],
            git_hosts: vec!["gitlab.example.com".into()],
            extra_domains: vec![],
            extra_ports: vec![],
            worktree: None,
            extra_read: vec![],
        }
    }

    #[test]
    fn claude_profile() {
        let p = SandboxPolicy::make(SandboxPurpose::Agent(AgentKind::Claude), &ctx());
        assert_eq!(p.name, "hearth-claude");
        assert!(p.read_write.contains(&"/Users/u/Library/Application Support/Hearth/agents/claude".to_string()));
        assert!(p.read_write.contains(&"/Users/u/Library/Keychains".to_string()));
        assert!(p.groups.contains(&"claude_code_macos".to_string()));
        assert!(p.seatbelt_rules.iter().any(|r| r.contains("/Users/u/p/.git/hooks")));
        assert_eq!(
            p.environment.get("CLAUDE_CONFIG_DIR").map(String::as_str),
            Some("/Users/u/Library/Application Support/Hearth/agents/claude")
        );
        let profile = p.profile();
        assert_eq!(profile["extends"], "default");
        assert_eq!(profile["network"]["network_profile"], "developer");
    }

    #[test]
    fn codex_may_read_its_program_but_not_the_real_home() {
        let p = SandboxPolicy::make(SandboxPurpose::Agent(AgentKind::Codex), &ctx());
        assert!(p.read.contains(&"/Users/u/.codex/packages".to_string()));
        assert!(!p.read.iter().chain(&p.read_write).any(|r| r == "/Users/u/.codex"));
    }

    #[test]
    fn plugin_folders_are_read_only() {
        let mut c = ctx();
        c.extra_read = vec!["/Users/u/Library/Application Support/Hearth/plugins/installed/m/p".into()];
        c.extra_domains = vec!["mcp.example.com".into()];
        let p = SandboxPolicy::make(SandboxPurpose::Agent(AgentKind::Claude), &c);
        assert!(p.read.contains(&c.extra_read[0]));
        assert!(!p.read_write.contains(&c.extra_read[0]));
        assert!(p.domains.contains(&"mcp.example.com".to_string()));
    }

    #[test]
    fn git_network_gets_ssh_and_hosts() {
        let p = SandboxPolicy::make(SandboxPurpose::GitNetwork, &ctx());
        assert!(p.read.contains(&"/Users/u/.ssh".to_string()));
        assert!(p.domains.contains(&"gitlab.example.com".to_string()));
        let local = SandboxPolicy::make(SandboxPurpose::GitLocal, &ctx());
        assert!(!local.read.contains(&"/Users/u/.ssh".to_string()));
        assert!(!local.domains.contains(&"gitlab.example.com".to_string()));
    }

    #[test]
    fn credentials_routes() {
        let mut c = ctx();
        c.settings.credentials = vec![Credential {
            name: "GITHUB_TOKEN".into(),
            mode: CredentialMode::Proxy,
            upstream: "https://api.github.com".into(),
            header: "".into(),
            format: "token".into(),
            enabled: true,
            basic: false,
        }];
        let p = SandboxPolicy::make(SandboxPurpose::Build, &c);
        let route = &p.credential_routes["github_token"];
        assert_eq!(route["inject_header"], "Authorization");
        assert_eq!(route["credential_format"], "{}");
        assert_eq!(p.credential_flags(), vec!["--credential", "github_token"]);
        assert!(p.seatbelt_rules.iter().any(|r| r.contains("localhost:*")));
    }

    #[test]
    fn basic_auth_route() {
        let mut c = ctx();
        c.settings.credentials = vec![Credential {
            name: "CONFLUENCE".into(),
            mode: CredentialMode::Proxy,
            upstream: "https://acme.atlassian.net".into(),
            header: "Authorization".into(),
            format: "Bearer {}".into(),
            enabled: true,
            basic: true,
        }];
        let p = SandboxPolicy::make(SandboxPurpose::Build, &c);
        let route = &p.credential_routes["confluence"];
        assert_eq!(route["inject_mode"], "basic_auth");
        assert_eq!(route["credential_key"], "hearth_confluence");
        assert!(!route.contains_key("credential_format"));
    }

    #[test]
    #[cfg(unix)]
    fn gemini_protects_its_settings() {
        let p = SandboxPolicy::make(SandboxPurpose::Agent(AgentKind::Gemini), &ctx());
        assert!(p.read_write.contains(&"/Users/u/.gemini".to_string()));
        assert!(p.seatbelt_rules.iter().any(|r| r.contains(".gemini/settings.json")));
    }

    #[test]
    fn a_worktree_can_commit_but_not_change_the_repository_setup() {
        let mut c = ctx();
        c.worktree = Some(crate::worktrees::Worktree { path: "/Users/u/p".into(), repo: "/Users/u/main".into(), branch: "b".into(), base: "main".into(), admin: "b".into() });
        let git = "/Users/u/main/.git".to_string();
        let agent = SandboxPolicy::make(SandboxPurpose::Agent(AgentKind::Claude), &c);
        assert!(agent.read.contains(&git) && !agent.read_write.contains(&git));
        assert!(agent.read_write.contains(&format!("{git}/objects")) && agent.read_write.contains(&format!("{git}/worktrees/b")));
        assert!(!agent.read_write.iter().any(|p| p.starts_with(&git) && (p.contains("hooks") || p.contains("config"))));
        for purpose in [SandboxPurpose::Agent(AgentKind::Claude), SandboxPurpose::GitLocal] {
            let p = SandboxPolicy::make(purpose, &c);
            assert!(p.seatbelt_rules.iter().any(|r| r.contains("subpath") && r.contains("/Users/u/main/.git/hooks")));
        }
        assert!(SandboxPolicy::make(SandboxPurpose::GitLocal, &c).read_write.contains(&git));
        assert!(!SandboxPolicy::make(SandboxPurpose::GitLocal, &ctx()).read_write.contains(&git));
    }
}
