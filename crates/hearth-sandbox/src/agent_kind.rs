//! The agent CLIs Hearth can run in a sandbox. Each brings its own login; Hearth only
//! grants the paths and hosts that agent needs.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    Claude,
    Codex,
    Copilot,
    Opencode,
    Gemini,
    Shell,
}

/// How the agent tells Hearth that it is working, waiting or finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StatusSource {
    Hooks,
    Notify,
    Terminal,
}

/// Model and reasoning effort a session starts with (`None`: the agent's own default).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

impl LaunchOptions {
    pub fn is_none(&self) -> bool {
        self.model.is_none() && self.effort.is_none()
    }
}

/// What one agent needs on top of Hearth's base sandbox (project folder, toolchains).
#[derive(Debug, Clone, Default)]
pub struct AgentSandboxSpec {
    pub groups: Vec<&'static str>,
    pub domains: Vec<&'static str>,
    /// Login keychain access (Claude Code, Codex and Copilot keep their login there).
    pub keychain: bool,
    pub open_url_origins: Vec<&'static str>,
    pub allow_localhost: bool,
    pub open_ports: Vec<i64>,
    pub environment: BTreeMap<String, String>,
}

/// Catalog entry the UI shows in "Start agent" and the settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub kind: AgentKind,
    pub display_name: String,
    pub executable: String,
    pub install_hint: String,
    pub login_hint: String,
    pub can_login: bool,
    pub status_source: StatusSource,
    pub model_choices: Vec<String>,
    pub effort_choices: Vec<String>,
    /// Can run as a native chat (Agent Client Protocol) instead of in a terminal.
    pub chat: bool,
    pub installed: bool,
    pub path: Option<String>,
}

impl AgentKind {
    pub const ALL: [AgentKind; 6] =
        [AgentKind::Claude, AgentKind::Codex, AgentKind::Copilot, AgentKind::Opencode, AgentKind::Gemini, AgentKind::Shell];

    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Copilot => "copilot",
            Self::Opencode => "opencode",
            Self::Gemini => "gemini",
            Self::Shell => "shell",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Copilot => "GitHub Copilot CLI",
            Self::Opencode => "OpenCode",
            Self::Gemini => "Gemini CLI",
            Self::Shell => "Sandbox shell",
        }
    }

    /// Executable looked up on the login shell's PATH.
    pub fn executable(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Copilot => "copilot",
            Self::Opencode => "opencode",
            Self::Gemini => "gemini",
            Self::Shell => if cfg!(windows) { "cmd" } else { "zsh" },
        }
    }

    pub fn install_hint(self) -> &'static str {
        match self {
            Self::Claude => "npm install -g @anthropic-ai/claude-code",
            Self::Codex => "npm install -g @openai/codex",
            Self::Copilot => "npm install -g @github/copilot",
            Self::Opencode => if cfg!(windows) { "npm install -g opencode-ai" } else { "brew install opencode" },
            Self::Gemini => "npm install -g @google/gemini-cli",
            Self::Shell => "",
        }
    }

    pub fn status_source(self) -> StatusSource {
        match self {
            Self::Claude => StatusSource::Hooks,
            Self::Codex => StatusSource::Notify,
            _ => StatusSource::Terminal,
        }
    }

    /// Aliases the CLI resolves to its latest model, cheapest useful one first.
    pub fn model_choices(self) -> Vec<String> {
        match self {
            Self::Claude => ["sonnet", "haiku", "opus", "fable"].map(String::from).to_vec(),
            _ => vec![],
        }
    }

    pub fn effort_choices(self) -> Vec<String> {
        match self {
            Self::Claude => ["low", "medium", "high", "xhigh", "max"].map(String::from).to_vec(),
            Self::Codex => ["low", "medium", "high"].map(String::from).to_vec(),
            _ => vec![],
        }
    }

    /// Arguments for the chosen model and effort. Unknown values are dropped: the options are
    /// read back from Hearth's session list, so they are checked, not trusted.
    pub fn option_arguments(self, options: &LaunchOptions) -> Vec<String> {
        let model = options.model.clone().filter(|m| self.model_choices().contains(m));
        let effort = options.effort.clone().filter(|e| self.effort_choices().contains(e));
        let mut args = vec![];
        match self {
            Self::Claude => {
                if let Some(m) = model {
                    args.extend(["--model".into(), m]);
                }
                if let Some(e) = effort {
                    args.extend(["--effort".into(), e]);
                }
            }
            Self::Codex => {
                if let Some(e) = effort {
                    args.extend(["-c".into(), format!("model_reasoning_effort=\"{e}\"")]);
                }
            }
            _ => {}
        }
        args
    }

    /// Arguments for a fresh session, or one continuing `session_id` when the agent supports it.
    pub fn resume_arguments(self, session_id: Option<&str>) -> Vec<String> {
        match (self, session_id) {
            (Self::Claude, Some(id)) => vec!["--resume".into(), id.into()],
            (Self::Codex, Some(id)) => vec!["resume".into(), id.into()],
            (Self::Opencode, Some(id)) => vec!["--session".into(), id.into()],
            // Starts the session with this ID, or continues it when it already exists.
            (Self::Copilot, Some(id)) => vec!["--session-id".into(), id.into()],
            // No rc files: shell configs are denied inside the sandbox anyway.
            // Windows: cmd.exe without AutoRun commands (PowerShell cannot start in an AppContainer).
            (Self::Shell, _) if cfg!(windows) => vec!["/d".into()],
            (Self::Shell, _) => vec!["-f".into(), "-i".into()],
            _ => vec![],
        }
    }

    pub fn arguments(self, session_id: Option<&str>, options: &LaunchOptions) -> Vec<String> {
        let mut a = self.option_arguments(options);
        a.extend(self.resume_arguments(session_id));
        a
    }

    /// Whether Hearth can show the agent as a native chat (experimental): GitHub Copilot CLI
    /// over the Agent Client Protocol, Claude Code over the Agent SDK's stream-json protocol,
    /// Codex over its app-server protocol.
    pub fn supports_chat(self) -> bool {
        matches!(self, Self::Copilot | Self::Claude | Self::Codex)
    }

    /// Arguments that start the agent for a chat on stdio. Copilot chooses the conversation over
    /// the protocol (`session/load`); Claude's is added on the command line (see the host).
    pub fn chat_arguments(self) -> Vec<String> {
        match self {
            Self::Copilot => vec!["--acp".into(), "--no-auto-update".into()],
            Self::Claude => [
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--include-partial-messages",
                "--permission-prompts",
                "host",
                "--permission-prompt-tool",
                "stdio",
            ]
            .map(String::from)
            .to_vec(),
            Self::Codex => vec!["app-server".into()],
            _ => vec![],
        }
    }

    /// Arguments that start the agent's own login flow (`None`: log in from inside the agent).
    pub fn login_arguments(self) -> Option<Vec<String>> {
        match self {
            Self::Claude => Some(vec!["auth".into(), "login".into()]),
            Self::Codex => Some(vec!["login".into()]),
            Self::Opencode => Some(vec!["auth".into(), "login".into()]),
            Self::Copilot => Some(vec!["login".into()]),
            _ => None,
        }
    }

    pub fn login_hint(self) -> &'static str {
        match self {
            Self::Claude => "Runs “claude auth login” in the sandbox. Or type /login in a session.",
            Self::Codex => "Runs “codex login” in the sandbox.",
            Self::Copilot => "Runs “copilot login” in the sandbox. Or type /login in a session.",
            Self::Opencode => "Runs “opencode auth login” and asks for the provider.",
            Self::Gemini => "Gemini asks you to sign in on first start.",
            Self::Shell => "",
        }
    }

    pub fn sandbox(self) -> AgentSandboxSpec {
        let env = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        match self {
            Self::Claude => AgentSandboxSpec {
                groups: vec!["claude_code_macos"],
                domains: vec!["statsig.anthropic.com", "console.anthropic.com"],
                keychain: true,
                open_url_origins: vec!["https://claude.ai", "https://platform.claude.com", "https://console.anthropic.com"],
                environment: env(&[("DISABLE_AUTOUPDATER", "1")]),
                ..Default::default()
            },
            Self::Codex => AgentSandboxSpec {
                groups: vec!["codex_macos"],
                domains: vec!["chatgpt.com", "auth.openai.com", "ab.chatgpt.com"],
                keychain: true,
                open_url_origins: vec!["https://auth.openai.com", "https://chatgpt.com"],
                allow_localhost: true,
                open_ports: vec![1455],
                ..Default::default()
            },
            Self::Copilot => AgentSandboxSpec {
                domains: vec![
                    "api.githubcopilot.com",
                    "api.individual.githubcopilot.com",
                    "api.business.githubcopilot.com",
                    "api.enterprise.githubcopilot.com",
                    "copilot-proxy.githubusercontent.com",
                    "telemetry.individual.githubcopilot.com",
                    "origin-tracker.githubusercontent.com",
                ],
                keychain: true,
                open_url_origins: vec!["https://github.com"],
                ..Default::default()
            },
            Self::Opencode => AgentSandboxSpec {
                domains: vec!["models.dev", "opencode.ai", "api.githubcopilot.com", "api.individual.githubcopilot.com"],
                open_url_origins: vec!["https://github.com", "https://opencode.ai"],
                environment: env(&[("OPENCODE_DISABLE_AUTOUPDATE", "1")]),
                ..Default::default()
            },
            Self::Gemini => AgentSandboxSpec {
                domains: vec![
                    "cloudcode-pa.googleapis.com",
                    "oauth2.googleapis.com",
                    "www.googleapis.com",
                    "accounts.google.com",
                    "play.googleapis.com",
                ],
                open_url_origins: vec!["https://accounts.google.com"],
                allow_localhost: true,
                ..Default::default()
            },
            Self::Shell => AgentSandboxSpec::default(),
        }
    }

    pub fn locate(self) -> Option<std::path::PathBuf> {
        if self == Self::Shell {
            return Some(if cfg!(windows) { crate::windows::cmd_exe().into() } else { "/bin/zsh".into() });
        }
        hearth_core::env::which(self.executable())
    }

    pub fn info(self) -> AgentInfo {
        let path = self.locate();
        AgentInfo {
            kind: self,
            display_name: self.display_name().into(),
            executable: self.executable().into(),
            install_hint: self.install_hint().into(),
            login_hint: self.login_hint().into(),
            can_login: self.login_arguments().is_some(),
            status_source: self.status_source(),
            model_choices: self.model_choices(),
            effort_choices: self.effort_choices(),
            chat: self.supports_chat(),
            installed: path.is_some(),
            path: path.map(|p| hearth_core::paths::to_slash(&p)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_checked() {
        let o = LaunchOptions { model: Some("--evil".into()), effort: Some("high".into()) };
        assert_eq!(AgentKind::Claude.option_arguments(&o), vec!["--effort", "high"]);
        assert_eq!(AgentKind::Codex.option_arguments(&o), vec!["-c", "model_reasoning_effort=\"high\""]);
    }

    #[test]
    fn resume() {
        assert_eq!(AgentKind::Claude.resume_arguments(Some("abc")), vec!["--resume", "abc"]);
        let shell: Vec<&str> = if cfg!(windows) { vec!["/d"] } else { vec!["-f", "-i"] };
        assert_eq!(AgentKind::Shell.resume_arguments(None), shell);
        assert!(AgentKind::Gemini.resume_arguments(Some("x")).is_empty());
        assert_eq!(AgentKind::Copilot.resume_arguments(Some("abc")), vec!["--session-id", "abc"]);
    }

    #[test]
    fn chat() {
        assert!(AgentKind::Copilot.supports_chat());
        assert_eq!(AgentKind::Copilot.chat_arguments()[0], "--acp");
        assert!(AgentKind::Claude.supports_chat() && AgentKind::Claude.chat_arguments().contains(&"stream-json".to_string()));
        assert!(AgentKind::Codex.supports_chat() && AgentKind::Codex.chat_arguments() == ["app-server"]);
        assert!(!AgentKind::Gemini.supports_chat() && AgentKind::Gemini.chat_arguments().is_empty());
    }
}
