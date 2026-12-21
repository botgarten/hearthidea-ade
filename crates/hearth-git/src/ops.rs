//! Fixed Git operations that run in Hearth's nono sandbox, never on the host: commit, merge,
//! stash, push, fetch, fast-forward and clone. `.gitLocal` has no network and no keys;
//! `.gitNetwork` may read SSH keys and the keychain but takes transport settings only from
//! the user's global configuration, never from the repository.

use crate::host::OpResult;
use hearth_core::text::shell_quote;
use hearth_sandbox::{CommandRequest, SandboxPurpose};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::process::{Command, Stdio};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum GitOperation {
    Fetch,
    FetchUpstream,
    FastForward,
    Clone { url: String },
    Commit { message: String, #[serde(default)] amend: bool },
    Merge { branch: String },
    MergeAbort,
    Stash { message: String, #[serde(default)] include_untracked: bool },
    StashApply { index: u32 },
    StashPop { index: u32 },
    StashDrop { index: u32 },
    Push { branch: String, #[serde(default)] set_upstream: bool },
}

impl GitOperation {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Fetch | Self::FetchUpstream => "fetch",
            Self::FastForward | Self::Merge { .. } => "merge",
            Self::MergeAbort => "merge-abort",
            Self::Clone { .. } => "clone",
            Self::Commit { .. } => "commit",
            Self::Stash { .. } | Self::StashApply { .. } | Self::StashPop { .. } | Self::StashDrop { .. } => "stash",
            Self::Push { .. } => "push",
        }
    }

    pub fn needs_network(&self) -> bool {
        matches!(self, Self::Fetch | Self::FetchUpstream | Self::Clone { .. } | Self::Push { .. })
    }

    pub fn purpose(&self) -> SandboxPurpose {
        if self.needs_network() { SandboxPurpose::GitNetwork } else { SandboxPurpose::GitLocal }
    }
}

static REF: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[A-Za-z0-9._/+#@-]+$").unwrap());
static SCP_URL: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[A-Za-z0-9._-]+@[A-Za-z0-9.-]+:[^\s]+$").unwrap());

/// Branch or ref names from the UI: plain refname characters, never an option.
pub fn valid_ref(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 200
        && !v.starts_with('-')
        && !v.starts_with('/')
        && !v.ends_with('/')
        && !v.contains("..")
        && !v.contains("@{")
        && !v.ends_with(".lock")
        && !v.ends_with('.')
        && REF.is_match(v)
}

pub fn valid_message(v: &str) -> bool {
    !v.trim().is_empty() && v.chars().count() <= 10_000 && !v.contains('\0')
}

pub fn valid_clone_url(v: &str) -> bool {
    if v.is_empty() || v.chars().any(char::is_control) {
        return false;
    }
    if SCP_URL.is_match(v) {
        return true;
    }
    let Ok(u) = url::Url::parse(v) else { return false };
    let scheme_ok = u.scheme() == "https" || u.scheme() == "ssh";
    scheme_ok
        && u.host_str().is_some_and(|h| !h.is_empty())
        && u.password().is_none()
        && u.query().is_none()
        && u.fragment().is_none()
        && (u.scheme() != "https" || u.username().is_empty())
        && !u.path().is_empty()
        && u.path() != "/"
}

fn global_config(args: &[&str]) -> Vec<String> {
    let git = if cfg!(windows) { crate::host::windows_git() } else { "/usr/bin/git".into() };
    let mut c = Command::new(git);
    hearth_core::env::no_window(&mut c);
    c
        .arg("config")
        .arg("--global")
        .args(args)
        .current_dir(hearth_core::paths::home())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.is_empty()).map(String::from).collect())
        .unwrap_or_default()
}

/// Commits need an author; it comes from ~/.gitconfig, never from the repository.
pub static GLOBAL_IDENTITY: Lazy<(Option<String>, Option<String>)> = Lazy::new(|| {
    (global_config(&["--get", "user.name"]).pop(), global_config(&["--get", "user.email"]).pop())
});

static GLOBAL_TRANSPORT: Lazy<(String, Vec<String>)> = Lazy::new(|| {
    let helpers = global_config(&["--get-all", "credential.helper"]);
    (
        global_config(&["--get", "core.sshCommand"])
            .pop()
            .unwrap_or_else(|| if cfg!(windows) { "ssh".into() } else { "/usr/bin/ssh".into() }),
        // Windows: Git Credential Manager, which ships with Git for Windows.
        if !helpers.is_empty() {
            helpers
        } else if cfg!(windows) {
            vec!["manager".into()]
        } else {
            vec!["osxkeychain".into()]
        },
    )
});

fn local_prefix(identity: bool) -> Vec<String> {
    let mut p: Vec<String> = [
        "/usr/bin/env",
        "-u",
        "GIT_EDITOR",
        "GIT_TERMINAL_PROMPT=0",
        "GIT_EDITOR=true",
        "/usr/bin/git",
        "--no-pager",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "diff.external=",
        "-c",
        "submodule.recurse=false",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "tag.gpgsign=false",
    ]
    .map(String::from)
    .to_vec();
    if identity {
        if let Some(n) = &GLOBAL_IDENTITY.0 {
            p.extend(["-c".into(), format!("user.name={n}")]);
        }
        if let Some(e) = &GLOBAL_IDENTITY.1 {
            p.extend(["-c".into(), format!("user.email={e}")]);
        }
    }
    p
}

fn join(words: Vec<String>) -> String {
    words.iter().map(|w| shell_quote(w)).collect::<Vec<_>>().join(" ")
}

impl GitOperation {
    /// Only fixed operations, never an arbitrary command supplied by a repository.
    pub fn command(&self, repo_overrides: &[String]) -> Result<String, String> {
        self.words(repo_overrides).map(join)
    }

    /// The command as words: `/usr/bin/env` assignments, then Git and its arguments.
    pub fn words(&self, repo_overrides: &[String]) -> Result<Vec<String>, String> {
        let s =|v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let args: Vec<String> = match self {
            Self::Commit { message, amend } => {
                if !valid_message(message) {
                    return Err("The commit message is empty or invalid.".into());
                }
                if GLOBAL_IDENTITY.0.is_none() || GLOBAL_IDENTITY.1.is_none() {
                    return Err("Git needs your name and email: git config --global user.name / user.email.".into());
                }
                let mut w = local_prefix(true);
                w.extend(s(&["commit", "--no-verify", "--no-gpg-sign"]));
                if *amend {
                    w.push("--amend".into());
                }
                w.extend(["-m".into(), message.clone()]);
                return Ok(w);
            }
            Self::Merge { branch } => {
                if !valid_ref(branch) {
                    return Err("Invalid branch name.".into());
                }
                let mut w = local_prefix(true);
                w.extend(s(&["merge", "--no-edit", "--no-verify", "--no-gpg-sign", "--no-stat", branch]));
                return Ok(w);
            }
            Self::MergeAbort => {
                let mut w = local_prefix(false);
                w.extend(s(&["merge", "--abort"]));
                return Ok(w);
            }
            Self::Stash { message, include_untracked } => {
                if message.chars().any(char::is_control) || message.chars().count() > 200 {
                    return Err("Invalid stash message.".into());
                }
                let mut w = local_prefix(true);
                w.extend(s(&["stash", "push"]));
                if *include_untracked {
                    w.push("--include-untracked".into());
                }
                if !message.is_empty() {
                    w.extend(["-m".into(), message.clone()]);
                }
                return Ok(w);
            }
            Self::StashApply { index } | Self::StashPop { index } | Self::StashDrop { index } => {
                if *index >= 1000 {
                    return Err("Invalid stash.".into());
                }
                let verb = match self {
                    Self::StashApply { .. } => "apply",
                    Self::StashPop { .. } => "pop",
                    _ => "drop",
                };
                let mut w = local_prefix(true);
                w.extend(["stash".into(), verb.into(), format!("stash@{{{index}}}")]);
                return Ok(w);
            }
            Self::FastForward => {
                // No network, no keys: the checkout (and any filter it triggers) runs with an agent's rights.
                return Ok(s(&[
                    "/usr/bin/git",
                    "--no-pager",
                    "-c",
                    "core.fsmonitor=false",
                    "-c",
                    "core.hooksPath=/dev/null",
                    "-c",
                    "submodule.recurse=false",
                    "merge",
                    "--ff-only",
                    "--no-edit",
                    "@{u}",
                ]));
            }
            Self::Push { branch, set_upstream } => {
                if !valid_ref(branch) {
                    return Err("Invalid branch name.".into());
                }
                let mut a = s(&["push", "--no-verify", "--no-recurse-submodules", "--progress"]);
                if *set_upstream {
                    a.extend(s(&["--set-upstream", "origin", branch]));
                } else {
                    a.extend(["origin".into(), format!("HEAD:refs/heads/{branch}")]);
                }
                a
            }
            Self::Fetch => s(&["fetch", "--all", "--prune", "--no-recurse-submodules", "--progress"]),
            Self::FetchUpstream => s(&["fetch", "--prune", "--no-recurse-submodules", "--progress"]),
            Self::Clone { url } => {
                if !valid_clone_url(url) {
                    return Err("Please use an HTTPS or SSH Git URL without a password.".into());
                }
                s(&["clone", "--progress", "--no-recurse-submodules", "--", url, "."])
            }
        };
        let mut prefix = s(&[
            "/usr/bin/env",
            "-u",
            "GIT_SSH_COMMAND",
            "-u",
            "GIT_SSH",
            "-u",
            "GIT_PROXY_COMMAND",
            "GIT_TERMINAL_PROMPT=0",
            "GCM_INTERACTIVE=never",
            "GIT_ASKPASS=/usr/bin/false",
            "SSH_ASKPASS=/usr/bin/false",
            "SSH_ASKPASS_REQUIRE=never",
            "/usr/bin/git",
            "--no-pager",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "diff.external=",
            "-c",
            "submodule.recurse=false",
            "-c",
            "protocol.ext.allow=never",
            "-c",
            "protocol.file.allow=never",
            "-c",
            "core.gitProxy=",
        ]);
        prefix.extend(repo_overrides.iter().cloned());
        prefix.extend(["-c".into(), format!("core.sshCommand={}", GLOBAL_TRANSPORT.0), "-c".into(), "credential.helper=".into()]);
        for h in &GLOBAL_TRANSPORT.1 {
            prefix.extend(["-c".into(), format!("credential.helper={h}")]);
        }
        prefix.extend(args);
        Ok(prefix)
    }
}

/// Runs one operation in its sandbox in `root` and waits for it (at most 10 minutes).
pub fn run(op: &GitOperation, root: &str) -> OpResult {
    let overrides = if op.needs_network() && !matches!(op, GitOperation::Clone { .. }) {
        match crate::host::network_sandbox_overrides(root) {
            Some(o) => o,
            None => return OpResult::fail("The Git configuration could not be read safely."),
        }
    } else {
        vec![]
    };
    let words = match op.words(&overrides) {
        Ok(w) => w,
        Err(e) => return OpResult::fail(e),
    };
    let launch = if cfg!(windows) {
        // Git for Windows cannot run its transports and the credential manager inside an
        // AppContainer: on the host, with the same fixed options and no hooks.
        host_launch(&words, root)
    } else {
        match sandboxed_launch(op, words, root) {
            Ok(l) => l,
            Err(e) => return OpResult::fail(format!("{e}\nNothing was run on the host.")),
        }
    };
    let (code, output) = run_launch(&launch, Duration::from_secs(600));
    finish(op, code, output)
}

/// Windows: the words as a direct Git process. The `/usr/bin/env` assignments become the
/// environment, macOS paths their Windows counterparts.
pub fn host_launch(words: &[String], root: &str) -> hearth_sandbox::Launch {
    let mut environment: BTreeMap<String, String> = std::env::vars().filter(|(k, _)| !k.to_uppercase().starts_with("GIT_")).collect();
    let mut rest = words;
    if rest.first().map(String::as_str) == Some("/usr/bin/env") {
        rest = &rest[1..];
        loop {
            match rest.first().map(String::as_str) {
                Some("-u") if rest.len() > 1 => {
                    environment.remove(&rest[1]);
                    rest = &rest[2..];
                }
                Some(w) if w.contains('=') && !w.starts_with('/') => {
                    let (k, v) = w.split_once('=').unwrap_or_default();
                    environment.insert(k.into(), v.replace("/usr/bin/false", "false"));
                    rest = &rest[1..];
                }
                _ => break,
            }
        }
    }
    let arguments: Vec<String> = rest
        .iter()
        .skip(1)
        .map(|w| w.replace("core.hooksPath=/dev/null", &format!("core.hooksPath={}", crate::host::NULL_DEVICE)))
        .collect();
    environment.entry("GIT_TERMINAL_PROMPT".into()).or_insert_with(|| "0".into());
    environment.insert("PATH".into(), hearth_core::env::path_value(&[]));
    hearth_sandbox::Launch {
        executable: crate::host::windows_git(),
        arguments,
        environment,
        directory: hearth_core::paths::resolve(root),
        sandboxed: false,
        lease: None,
    }
}

fn sandboxed_launch(op: &GitOperation, words: Vec<String>, root: &str) -> hearth_core::HearthResult<hearth_sandbox::Launch> {
    let script = join(words);
    let git_hosts = if op.needs_network() {
        match op {
            GitOperation::Clone { url } => crate::host::host_of(url).into_iter().collect(),
            _ => crate::host::remote_hosts(root),
        }
    } else {
        vec![]
    };
    hearth_sandbox::manager::prepare_command(CommandRequest {
        purpose: op.purpose(),
        root,
        cwd: None,
        script,
        open_ports: vec![],
        git_hosts,
        extra_env: BTreeMap::new(),
    })
}

fn finish(op: &GitOperation, code: Option<i32>, output: String) -> OpResult {
    let ok = code == Some(0);
    let output = output.trim().to_string();
    let fallback = match code {
        Some(0) => format!("Git {} finished", op.name()),
        Some(c) => format!("Git {}: exit {c}", op.name()),
        None => format!("Git {}: timed out", op.name()),
    };
    OpResult { ok, output: if output.is_empty() { fallback } else { output } }
}

/// Pull = fetch in `.gitNetwork`, then fast-forward in `.gitLocal`.
pub fn pull(root: &str) -> OpResult {
    let fetched = run(&GitOperation::FetchUpstream, root);
    if !fetched.ok {
        return fetched;
    }
    let merged = run(&GitOperation::FastForward, root);
    OpResult { ok: merged.ok, output: format!("{}\n{}", fetched.output, merged.output).trim().to_string() }
}

/// Clones into a new folder `destination` (created here; the sandbox works inside it).
pub fn clone(url: &str, destination: &str) -> OpResult {
    if std::path::Path::new(destination).exists() {
        return OpResult::fail("The target folder already exists.");
    }
    if let Err(e) = std::fs::create_dir_all(destination) {
        return OpResult::fail(e.to_string());
    }
    let r = run(&GitOperation::Clone { url: url.into() }, destination);
    if !r.ok {
        let _ = std::fs::remove_dir_all(destination);
    }
    r
}

pub(crate) fn run_launch(launch: &hearth_sandbox::Launch, timeout: Duration) -> (Option<i32>, String) {
    use std::io::Read;
    let mut cmd = Command::new(&launch.executable);
    cmd.args(&launch.arguments)
        .env_clear()
        .envs(&launch.environment)
        .current_dir(&launch.directory)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hearth_core::env::no_window(&mut cmd);
    let mut child = match cmd
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return (Some(-1), e.to_string()),
    };
    let mut so = child.stdout.take();
    let mut se = child.stderr.take();
    let h1 = std::thread::spawn(move || {
        let mut s = Vec::new();
        if let Some(o) = so.as_mut() {
            let _ = o.read_to_end(&mut s);
        }
        s
    });
    let h2 = std::thread::spawn(move || {
        let mut s = Vec::new();
        if let Some(o) = se.as_mut() {
            let _ = o.read_to_end(&mut s);
        }
        s
    });
    let start = std::time::Instant::now();
    let code = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.code(),
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => break Some(-1),
        }
    };
    let mut out = h1.join().unwrap_or_default();
    out.extend(h2.join().unwrap_or_default());
    let tail = &out[out.len().saturating_sub(200_000)..];
    (code, String::from_utf8_lossy(tail).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refs() {
        assert!(valid_ref("feature/x-1"));
        assert!(!valid_ref("-f"));
        assert!(!valid_ref("a..b"));
        assert!(!valid_ref("a b"));
        assert!(!valid_ref("x.lock"));
    }

    #[test]
    fn clone_urls() {
        assert!(valid_clone_url("git@github.com:a/b.git"));
        assert!(valid_clone_url("https://github.com/a/b"));
        assert!(!valid_clone_url("https://user:pw@github.com/a/b"));
        assert!(!valid_clone_url("file:///etc"));
        assert!(!valid_clone_url("ext::sh -c x"));
    }

    #[test]
    fn push_never_forces() {
        let c = GitOperation::Push { branch: "main".into(), set_upstream: false }.command(&[]).unwrap();
        assert!(c.contains("'HEAD:refs/heads/main'") && !c.contains("--force"));
        assert!(GitOperation::Push { branch: "--force".into(), set_upstream: false }.command(&[]).is_err());
    }

    #[test]
    fn merge_quotes_branch() {
        let c = GitOperation::MergeAbort.command(&[]).unwrap();
        assert!(c.contains("'core.hooksPath=/dev/null'"));
    }
}

#[cfg(test)]
mod serde_tests {
    use super::GitOperation;
    #[test]
    fn camel_case_fields() {
        let op: GitOperation = serde_json::from_str(r#"{"op":"push","branch":"main","setUpstream":true}"#).unwrap();
        assert_eq!(op, GitOperation::Push { branch: "main".into(), set_upstream: true });
        let op: GitOperation = serde_json::from_str(r#"{"op":"stashPop","index":1}"#).unwrap();
        assert_eq!(op, GitOperation::StashPop { index: 1 });
    }
}
