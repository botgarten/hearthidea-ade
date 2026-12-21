//! The user's own sandbox rules on top of Hearth's defaults, in
//! `~/Library/Application Support/Hearth/settings.json` (same file and format as Hearth 1.x).
//! Never part of a repository, so an agent cannot widen its own sandbox.

use crate::paths;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub struct Folder {
    pub path: String,
    #[serde(default)]
    pub write: bool,
}

/// Extra folders for sandboxes started in `root` (exactly that folder).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub root: String,
    #[serde(default)]
    pub folders: Vec<Folder>,
    /// `JAVA_HOME` for builds in this workspace; none: the login shell's `JAVA_HOME`, else the build tool's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jdk: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CredentialMode {
    #[default]
    Proxy,
    Env,
}

/// A secret from the keychain (service "nono"), given to every sandbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credential {
    /// Upper-case name, e.g. GITHUB_TOKEN; also the environment variable inside the sandbox.
    pub name: String,
    #[serde(default)]
    pub mode: CredentialMode,
    /// proxy: the API origin the secret is sent to, e.g. https://api.github.com
    #[serde(default)]
    pub upstream: String,
    #[serde(default = "default_header")]
    pub header: String,
    /// `{}` is replaced by the secret.
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// proxy: HTTP Basic auth (e.g. Atlassian Cloud). The secret is `user:token`;
    /// `header` and `format` don't apply.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub basic: bool,
}

fn default_header() -> String {
    "Authorization".into()
}
fn default_format() -> String {
    "Bearer {}".into()
}

static CREDENTIAL_NAME: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[A-Z][A-Z0-9_]{1,63}$").unwrap());
static DOMAIN: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(\*\.)?[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+$").unwrap());

impl Credential {
    pub fn keychain_account(&self) -> String {
        Self::account_for(&self.name)
    }
    /// The keychain account of a secret. nono takes it as `credential_key`, which allows
    /// only letters, digits and underscores.
    pub fn account_for(name: &str) -> String {
        format!("hearth_{}", name.to_lowercase())
    }
    /// Accounts earlier versions stored the same secret under.
    pub fn legacy_accounts(name: &str) -> [String; 2] {
        [format!("hearth.{name}"), format!("hearth.{}", name.to_lowercase())]
    }
    pub fn route_name(&self) -> String {
        self.name.to_lowercase()
    }
    /// Sandbox variable with the proxy address (nono's naming: route name + _BASE_URL).
    pub fn base_url_variable(&self) -> String {
        format!("{}_BASE_URL", self.name.to_uppercase())
    }
    pub fn valid_name(name: &str) -> bool {
        CREDENTIAL_NAME.is_match(name) && !name.starts_with("NONO_")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SandboxSettings {
    /// Off: agents, Build & Deployment and Git run directly on the Mac, without nono.
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub domains: Vec<String>,
    #[serde(default)]
    pub ports: Vec<i64>,
    #[serde(default)]
    pub folders: Vec<Folder>,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub credentials: Vec<Credential>,
    /// Claude Code, Codex and Copilot keep their login in the keychain.
    #[serde(default = "yes")]
    pub agent_keychain: bool,
    /// Git pane over SSH: read ~/.ssh, write known_hosts, TCP port 22.
    #[serde(default = "yes", rename = "gitSSH")]
    pub git_ssh: bool,
}

impl Default for SandboxSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            domains: vec![],
            ports: vec![],
            folders: vec![],
            projects: vec![],
            credentials: vec![],
            agent_keychain: true,
            git_ssh: true,
        }
    }
}

impl SandboxSettings {
    pub fn path() -> std::path::PathBuf {
        paths::support_dir().join("settings.json")
    }

    pub fn load() -> Self {
        std::fs::read(Self::path())
            .ok()
            .and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> crate::HearthResult<()> {
        std::fs::create_dir_all(paths::support_dir())?;
        let data = serde_json::to_vec_pretty(self)?;
        let tmp = Self::path().with_extension("json.tmp");
        std::fs::write(&tmp, data)?;
        std::fs::rename(tmp, Self::path())?;
        Ok(())
    }

    pub fn project(&self, root: &str) -> Option<&Project> {
        let resolved = paths::resolve(root);
        self.projects.iter().find(|p| paths::resolve(&p.root) == resolved)
    }

    /// A hostname, `*.suffix` or an https URL with a path glob, as nono accepts them.
    pub fn valid_domain(value: &str) -> bool {
        let v = value.trim();
        if v.is_empty() || v.contains(' ') {
            return false;
        }
        if let Some(rest) = v.strip_prefix("https://") {
            let host = rest.split('/').next().unwrap_or("");
            return host.contains('.');
        }
        DOMAIN.is_match(v)
    }

    /// Extra folders from the settings: below home, never a protected area.
    pub fn valid_folder(path: &str, home: &str, support: &str) -> Option<String> {
        let resolved = paths::resolve(&paths::expand(path, home));
        if !paths::is_inside(&resolved, home) {
            return Some("Only folders inside your home folder.".into());
        }
        protected_reason(&resolved, home, support)
    }
}

/// iCloud Drive, iCloud app "Documents" folders and File Provider folders in
/// ~/Library/CloudStorage hold documents, not settings.
pub fn is_cloud_folder(resolved: &str, home: &str) -> bool {
    let icloud = format!("{home}/Library/Mobile Documents/");
    if let Some(rest) = resolved.strip_prefix(&icloud) {
        let parts: Vec<&str> = rest.split('/').collect();
        let Some(container) = parts.first() else { return false };
        if container.is_empty() || parts.iter().any(|p| *p == ".." || p.is_empty()) {
            return false;
        }
        if *container == "com~apple~CloudDocs" {
            return true;
        }
        return container.starts_with("iCloud~") && parts.len() >= 2 && parts[1] == "Documents";
    }
    let storage = format!("{home}/Library/CloudStorage/");
    if let Some(rest) = resolved.strip_prefix(&storage) {
        let parts: Vec<&str> = rest.split('/').collect();
        return !parts.is_empty() && !parts.iter().any(|p| *p == ".." || p.is_empty() || *p == ".");
    }
    false
}

/// Why a folder must not be given to a sandbox, or `None`. Covers the folder itself,
/// anything inside a protected area and any folder that contains one.
pub fn protected_reason(resolved: &str, home: &str, support: &str) -> Option<String> {
    if cfg!(windows) {
        // Paths compare case-insensitively; AppData plays the role of ~/Library.
        let lower = |s: &str| s.replace('\\', "/").to_lowercase();
        return protected_reason_in(
            &lower(resolved),
            &lower(home),
            &lower(support),
            &["/.ssh", "/.gnupg", "/.aws", "/.azure", "/.kube", "/.docker", "/appdata/local/microsoft/credentials", "/appdata/roaming/microsoft/credentials"],
            &[
                "/appdata", "/ntuser.dat", "/.claude", "/.claude.json", "/.codex", "/.gemini", "/.copilot", "/.config",
                "/.bashrc", "/.bash_profile", "/.profile", "/.gitconfig", "/documents/windowspowershell", "/documents/powershell",
            ],
            "/appdata",
            "Windows",
        );
    }
    protected_reason_in(
        resolved,
        home,
        support,
        &["/.ssh", "/.gnupg", "/.aws", "/Library/Keychains", "/Library/Cookies"],
        &[
            "/Library", "/.claude", "/.claude.json", "/.codex", "/.gemini", "/.copilot", "/.config", "/.zshrc",
            "/.zprofile", "/.bashrc", "/.bash_profile", "/.profile",
        ],
        "/Library",
        "macOS",
    )
}

fn protected_reason_in(
    resolved: &str,
    home: &str,
    support: &str,
    credential_dirs: &[&str],
    configuration_dirs: &[&str],
    library: &str,
    system: &str,
) -> Option<String> {
    let credentials: Vec<String> = credential_dirs.iter().map(|s| format!("{home}{s}")).collect();
    let mut configuration: Vec<String> = vec![support.to_string()];
    configuration.extend(configuration_dirs.iter().map(|s| format!("{home}{s}")));
    let library = format!("{home}{library}");
    let overlaps = |protected: &String| -> bool {
        if *protected == library && is_cloud_folder(resolved, home) {
            return false;
        }
        resolved == protected
            || resolved.starts_with(&format!("{protected}/"))
            || protected.starts_with(&format!("{resolved}/"))
    };
    if credentials.iter().any(overlaps) {
        return Some("This folder contains credentials and stays blocked.".into());
    }
    if configuration.iter().any(overlaps) {
        return Some(format!("This folder contains settings of HIDE, {system} or an agent and stays blocked."));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "/Users/u";
    const S: &str = "/Users/u/Library/Application Support/Hearth";

    #[test]
    fn domains() {
        assert!(SandboxSettings::valid_domain("api.example.com"));
        assert!(SandboxSettings::valid_domain("*.example.com"));
        assert!(SandboxSettings::valid_domain("https://example.com/path/*"));
        assert!(!SandboxSettings::valid_domain("localhost"));
        assert!(!SandboxSettings::valid_domain("a b.com"));
    }

    #[test]
    #[cfg(unix)]
    fn protected_folders() {
        assert!(protected_reason("/Users/u/.ssh", H, S).is_some());
        assert!(protected_reason("/Users/u", H, S).is_some(), "home contains protected folders");
        assert!(protected_reason("/Users/u/Library/Preferences", H, S).is_some());
        assert!(protected_reason("/Users/u/Library/Mobile Documents/com~apple~CloudDocs/p", H, S).is_none());
        assert!(protected_reason("/Users/u/Library/CloudStorage/Dropbox/p", H, S).is_none());
        assert!(protected_reason("/Users/u/IdeaProjects/x", H, S).is_none());
    }

    #[test]
    fn tilde_folders_are_allowed() {
        assert_eq!(SandboxSettings::valid_folder("~/.m2", H, S), None);
        assert!(SandboxSettings::valid_folder("~/.ssh", H, S).is_some());
    }

    #[test]
    fn credentials() {
        assert!(Credential::valid_name("GITHUB_TOKEN"));
        assert!(!Credential::valid_name("NONO_X"));
        assert!(!Credential::valid_name("lower"));
        // nono refuses a profile whose credential_key has other characters.
        let key = Credential::account_for("CONFLUENCE_2");
        assert_eq!(key, "hearth_confluence_2");
        assert!(key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    }

    #[test]
    fn reads_hearth1_settings() {
        let json = r#"{"enabled":true,"domains":["x.com"],"gitSSH":false,"agentKeychain":true,
            "credentials":[{"name":"GH","mode":"env","upstream":"","header":"Authorization","format":"Bearer {}","enabled":true}]}"#;
        let s: SandboxSettings = serde_json::from_str(json).unwrap();
        assert!(!s.git_ssh);
        assert_eq!(s.credentials[0].mode, CredentialMode::Env);
    }

    #[test]
    #[cfg(windows)]
    fn protected_folders_on_windows() {
        const H: &str = "C:/Users/u";
        const S: &str = "C:/Users/u/AppData/Roaming/Hearth";
        assert!(protected_reason("C:/Users/u/.ssh", H, S).unwrap().contains("credentials"));
        assert!(protected_reason("c:/users/U/AppData/Local/x", H, S).is_some(), "case-insensitive");
        assert!(protected_reason("C:/Users/u", H, S).is_some(), "contains protected folders");
        assert!(protected_reason("C:/Users/u/Projects/app", H, S).is_none());
    }
}
