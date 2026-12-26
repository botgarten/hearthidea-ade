//! Hardened host Git: read-only queries and index-only changes. Every call runs under
//! `sandbox-exec` with no network and only Apple's Git allowed to execute, with all helpers,
//! hooks, pagers, filters and transports neutralised. Network commands and commits go through
//! the sandboxed path in `ops`.

use once_cell::sync::Lazy;
use serde::Serialize;
use std::path::Path;
use std::process::{Command, Stdio};

pub const SANDBOX_REQUIRED: &str = "This command must not run through the host Git path. Fetch, pull and clone use the app’s separate sandbox Git path.";

const HOST_OPTIONS: [&str; 24] = [
    "--no-pager",
    "--no-optional-locks",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "core.untrackedCache=false",
    "-c",
    "core.attributesFile=/dev/null",
    "-c",
    "core.pager=cat",
    "-c",
    "diff.external=",
    "-c",
    "credential.helper=",
    "-c",
    "core.sshCommand=/usr/bin/false",
    "-c",
    "core.gitProxy=",
    "-c",
    "protocol.allow=never",
    "-c",
    "submodule.recurse=false",
];

/// Git binaries the hardened host process may execute: Apple's shim and the real Git it hands
/// over to, wherever the selected developer directory is.
static GIT_EXECUTABLES: Lazy<Vec<String>> = Lazy::new(|| {
    let mut paths: Vec<String> = vec![
        "/usr/bin/git".into(),
        "/Library/Developer/CommandLineTools/usr/bin/git".into(),
        "/Applications/Xcode.app/Contents/Developer/usr/bin/git".into(),
    ];
    if let Ok(out) = Command::new("/usr/bin/xcrun").args(["--find", "git"]).env("PATH", "/usr/bin:/bin").output() {
        if out.status.success() {
            let found = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let real = hearth_core::paths::resolve(&found);
            for p in [found, real] {
                if p.starts_with('/') && p.ends_with("/git") && !paths.contains(&p) {
                    paths.push(p);
                }
            }
        }
    }
    paths
});

/// The null device for Git's config values: `NUL` on Windows.
pub const NULL_DEVICE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

/// Git for Windows on the PATH (Windows has no sandbox-exec: the hardening is the options and
/// the environment alone, as in the Electron client).
pub fn windows_git() -> String {
    hearth_core::env::which("git").map(|p| hearth_core::paths::to_slash(&p)).unwrap_or_else(|| "git".into())
}

pub(crate) fn host_command(args: &[String]) -> Command {
    if cfg!(windows) {
        let mut c = Command::new(windows_git());
        c.args(args);
        c.env_clear();
        for (k, v) in std::env::vars().filter(|(k, _)| !k.to_uppercase().starts_with("GIT_")) {
            c.env(k, v);
        }
        c.env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", NULL_DEVICE)
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_PAGER", "cat")
            .stdin(Stdio::null());
        hearth_core::env::no_window(&mut c);
        return c;
    }
    let allowed: String = GIT_EXECUTABLES
        .iter()
        .map(|p| format!("  (literal {})", hearth_sandbox::policy::sb_string(p)))
        .collect::<Vec<_>>()
        .join("\n");
    let profile = format!("(version 1)\n(allow default)\n(deny network*)\n(deny process-exec)\n(allow process-exec\n{allowed})");
    let mut c = Command::new("/usr/bin/sandbox-exec");
    c.arg("-p").arg(profile).arg("/usr/bin/git").args(args);
    c.env_clear();
    for (k, v) in std::env::vars().filter(|(k, _)| !k.starts_with("GIT_")) {
        c.env(k, v);
    }
    c.env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_PAGER", "cat")
        .stdin(Stdio::null());
    c
}

pub(crate) fn options() -> Vec<String> {
    HOST_OPTIONS
        .iter()
        .map(|s| if cfg!(windows) { s.replace("/dev/null", NULL_DEVICE).replace("/usr/bin/false", "false") } else { s.to_string() })
        .collect()
}

fn config_keys(dir: &str) -> Option<Vec<String>> {
    let mut args = options();
    args.extend(["-C", dir, "config", "--includes", "--null", "--name-only", "--list"].map(String::from));
    let out = host_command(&args).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        // An empty repository config is fine; anything else fails closed.
        return if out.stdout.is_empty() && out.status.code() == Some(1) { Some(vec![]) } else { None };
    }
    Some(String::from_utf8_lossy(&out.stdout).split('\0').filter(|s| !s.is_empty()).map(String::from).collect())
}

fn override_args(keys: impl Iterator<Item = String>) -> Vec<String> {
    let mut v: Vec<String> = keys.collect();
    v.sort();
    v.dedup();
    v.into_iter()
        .flat_map(|k| {
            let value = if k.to_lowercase().ends_with(".required") { "=false" } else { "=" };
            ["-c".to_string(), format!("{k}{value}")]
        })
        .collect()
}

/// Neutralises clean/smudge/process filters for host reads. `None`: config unreadable.
pub fn filter_overrides(dir: &str) -> Option<Vec<String>> {
    let keys = config_keys(dir)?;
    Some(override_args(keys.into_iter().filter(|k| k.to_lowercase().starts_with("filter."))))
}

/// Overrides for repository config keys that would execute something or hand out credentials
/// inside the Git network sandbox (which can read SSH keys and the keychain).
pub fn network_sandbox_overrides(dir: &str) -> Option<Vec<String>> {
    Some(network_overrides_for_keys(&config_keys(dir)?))
}

pub fn network_overrides_for_keys(keys: &[String]) -> Vec<String> {
    override_args(keys.iter().map(|k| k.to_lowercase()).filter(|k| {
        k.starts_with("filter.")
            || (k.starts_with("credential.") && k.ends_with(".helper"))
            || k == "core.askpass"
            || k.ends_with(".sshcommand")
            || k == "core.gitproxy"
    }))
}

fn safe_read_arguments(args: &[&str]) -> Option<Vec<String>> {
    let command = *args.first()?;
    if !["rev-parse", "status", "diff", "log", "for-each-ref", "ls-files", "config", "show", "stash", "blame", "cat-file"]
        .contains(&command)
    {
        return None;
    }
    if command == "stash" && args.get(1) != Some(&"list") {
        return None;
    }
    if command == "config" && !args.iter().any(|a| *a == "--get" || *a == "--get-regexp") {
        return None;
    }
    let mut v: Vec<String> = vec![command.into()];
    if ["diff", "show", "log"].contains(&command) {
        v.extend(["--no-ext-diff".into(), "--no-textconv".into()]);
    } else if command == "blame" {
        v.push("--no-textconv".into());
    }
    v.extend(args[1..].iter().map(|s| s.to_string()));
    Some(v)
}

/// A read-only query. `None` on failure (also when the exit code is not in `ok`).
pub fn run(args: &[&str], dir: &str, ok: &[i32]) -> Option<String> {
    let safe = safe_read_arguments(args)?;
    let filters = filter_overrides(dir)?;
    let mut all = options();
    all.extend(filters);
    all.extend(["-C".to_string(), dir.to_string()]);
    all.extend(safe);
    let out = host_command(&all).stderr(Stdio::null()).output().ok()?;
    let code = out.status.code().unwrap_or(-1);
    ok.contains(&code).then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn read(args: &[&str], dir: &str) -> Option<String> {
    run(args, dir, &[0])
}

pub fn toplevel(dir: &str) -> Option<String> {
    read(&["rev-parse", "--show-toplevel"], dir).map(|s| s.trim().to_string())
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    /// Porcelain v1 two-letter code, e.g. " M", "A ", "??".
    pub code: String,
    pub added: u32,
    pub removed: u32,
    pub staged: bool,
    pub unstaged: bool,
    pub conflict: bool,
    pub marker: String,
}

impl FileChange {
    pub fn new(path: String, code: String) -> Self {
        let conflict = ["DD", "AU", "UD", "UA", "DU", "AA", "UU"].contains(&code.as_str());
        let staged = code.len() == 2 && !conflict && code != "??" && !code.starts_with(' ');
        let unstaged = conflict || code == "??" || (code.len() == 2 && !code.ends_with(' '));
        let marker = if conflict {
            "!".into()
        } else {
            let t = code.trim();
            if t == "??" { "U".into() } else { t.chars().next().map(String::from).unwrap_or_default() }
        };
        FileChange { path, code, added: 0, removed: 0, staged, unstaged, conflict, marker }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Stash {
    pub index: u32,
    pub subject: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub is_repo: bool,
    pub root: String,
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub changes: Vec<FileChange>,
    pub recent_commits: Vec<String>,
    pub merging: bool,
    /// First line of the message Git prepared for the merge commit.
    pub merge_message: Option<String>,
    pub stashes: Vec<Stash>,
    pub remote_url: Option<String>,
}

pub fn parse_branch(header: &str, s: &mut Snapshot) {
    let mut rest = header.to_string();
    if let Some(i) = rest.find(" [") {
        let info = rest[i + 2..].trim_end_matches(']').to_string();
        for part in info.split(',') {
            let kv: Vec<&str> = part.trim().split(' ').collect();
            if kv.len() == 2 {
                if let Ok(n) = kv[1].parse() {
                    if kv[0] == "ahead" {
                        s.ahead = n
                    } else if kv[0] == "behind" {
                        s.behind = n
                    }
                }
            }
        }
        rest.truncate(i);
    }
    let rest = rest.strip_prefix("No commits yet on ").unwrap_or(&rest).to_string();
    let mut parts = rest.splitn(2, "...");
    s.branch = parts.next().unwrap_or_default().to_string();
    s.upstream = parts.next().map(String::from);
}

fn unquote(p: &str) -> String {
    p.trim_matches('"').to_string()
}

pub fn snapshot(dir: &str) -> Snapshot {
    let mut s = Snapshot::default();
    let Some(status) = read(&["status", "--porcelain=v1", "--branch", "--untracked-files=all"], dir) else { return s };
    s.is_repo = true;
    s.root = toplevel(dir).unwrap_or_else(|| dir.into());
    for line in status.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            parse_branch(h, &mut s);
        } else if line.len() > 3 {
            let mut path = line[3..].to_string();
            if let Some(i) = path.find(" -> ") {
                path = path[i + 4..].to_string();
            }
            s.changes.push(FileChange::new(unquote(&path), line[..2].to_string()));
        }
    }
    if let Some(numstat) = read(&["diff", "HEAD", "--numstat"], dir) {
        for line in numstat.lines() {
            let f: Vec<&str> = line.splitn(3, '\t').collect();
            if f.len() == 3 {
                if let Some(c) = s.changes.iter_mut().find(|c| c.path == f[2]) {
                    c.added = f[0].parse().unwrap_or(0);
                    c.removed = f[1].parse().unwrap_or(0);
                }
            }
        }
    }
    s.recent_commits =
        read(&["log", "--oneline", "-8"], dir).map(|o| o.lines().map(String::from).collect()).unwrap_or_default();
    s.merging = read(&["rev-parse", "--verify", "-q", "MERGE_HEAD"], dir).is_some();
    if s.merging {
        let file = read(&["rev-parse", "--git-path", "MERGE_MSG"], dir).map(|p| Path::new(dir).join(p.trim()));
        s.merge_message = file.and_then(|f| std::fs::read_to_string(f).ok()).and_then(|m| m.lines().next().map(String::from));
    }
    s.stashes = stashes(dir);
    s.remote_url = remote_url(dir);
    s
}

pub fn remote_url(dir: &str) -> Option<String> {
    read(&["config", "--get", "remote.origin.url"], dir).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Hosts of all remotes (the Git network sandbox may reach them).
pub fn remote_hosts(dir: &str) -> Vec<String> {
    let Some(out) = run(&["config", "--get-regexp", r"^remote\..*\.url$"], dir, &[0, 1]) else { return vec![] };
    let mut hosts: Vec<String> = out.lines().filter_map(|l| l.split_once(' ')).filter_map(|(_, u)| host_of(u)).collect();
    hosts.sort();
    hosts.dedup();
    hosts
}

pub fn host_of(remote: &str) -> Option<String> {
    let r = remote.trim();
    if let Ok(u) = url::Url::parse(r) {
        return u.host_str().map(String::from);
    }
    // scp-like: user@host:path
    let (before, _) = r.split_once(':')?;
    let host = before.rsplit('@').next()?;
    (!host.is_empty() && !host.contains('/')).then(|| host.to_string())
}

pub fn diff(path: &str, dir: &str, untracked: bool, staged: bool) -> String {
    if untracked {
        return run(&["diff", "--no-index", "--", "/dev/null", path], dir, &[0, 1]).unwrap_or_default();
    }
    if staged {
        return read(&["diff", "--cached", "--", path], dir).unwrap_or_default();
    }
    read(&["diff", "HEAD", "--", path], dir).unwrap_or_default()
}

/// File content at HEAD (or the index with `index`), for the editor's change bars and "Revert".
pub fn content_at_head(path: &str, dir: &str) -> Option<String> {
    if path.contains("..") || hearth_core::paths::looks_absolute(path) {
        return None;
    }
    read(&["show", &format!("HEAD:{path}")], dir)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    pub name: String,
    pub is_remote: bool,
    pub is_current: bool,
    pub upstream: Option<String>,
    pub track: Option<String>,
    pub subject: String,
    pub date: String,
}

impl Branch {
    /// Local branch name to use when checking out (remote "origin/x" → "x").
    pub fn local_name(&self) -> String {
        if !self.is_remote {
            return self.name.clone();
        }
        self.name.split_once('/').map(|(_, r)| r.to_string()).unwrap_or_else(|| self.name.clone())
    }
}

pub fn branches(dir: &str) -> Vec<Branch> {
    let format = "%(HEAD)\t%(refname)\t%(refname:short)\t%(upstream:short)\t%(upstream:track)\t%(contents:subject)\t%(committerdate:relative)";
    let Some(out) =
        read(&["for-each-ref", "--sort=-committerdate", &format!("--format={format}"), "refs/heads", "refs/remotes"], dir)
    else {
        return vec![];
    };
    out.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 7 || f[1].ends_with("/HEAD") {
                return None;
            }
            Some(Branch {
                name: f[2].into(),
                is_remote: f[1].starts_with("refs/remotes/"),
                is_current: f[0] == "*",
                upstream: (!f[3].is_empty()).then(|| f[3].into()),
                track: (!f[4].is_empty()).then(|| f[4].into()),
                subject: f[5].into(),
                date: f[6].into(),
            })
        })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct OpResult {
    pub ok: bool,
    pub output: String,
}

impl OpResult {
    pub fn fail(msg: impl Into<String>) -> Self {
        Self { ok: false, output: msg.into() }
    }
}

/// A mutating command that only touches the index or switches branches locally.
pub fn mutate(args: &[&str], dir: &str) -> OpResult {
    let Some(command) = args.first() else { return OpResult::fail(SANDBOX_REQUIRED) };
    // `rm` only ever touches the index here, never the working tree.
    let index_only = *command == "rm" && args.contains(&"--cached");
    if !index_only && !["add", "apply", "branch", "switch", "clean", "restore", "worktree"].contains(command) {
        return OpResult::fail(SANDBOX_REQUIRED);
    }
    let Some(filters) = filter_overrides(dir) else {
        return OpResult::fail("The Git configuration could not be read safely.");
    };
    if !filters.is_empty() {
        return OpResult::fail(format!("The repository uses filters. {SANDBOX_REQUIRED}"));
    }
    let mut all = options();
    all.extend(["-C".to_string(), dir.to_string()]);
    all.extend(args.iter().map(|s| s.to_string()));
    match host_command(&all).output() {
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&out.stderr));
            OpResult { ok: out.status.success(), output: text.trim().to_string() }
        }
        Err(e) => OpResult::fail(e.to_string()),
    }
}

pub fn checkout(branch: &Branch, dir: &str) -> OpResult {
    if !crate::ops::valid_ref(&branch.name) {
        return OpResult::fail("Invalid branch name.");
    }
    if !branch.is_remote {
        return mutate(&["switch", &branch.name], dir);
    }
    let local = branch.local_name();
    if branches(dir).iter().any(|b| !b.is_remote && b.name == local) {
        return mutate(&["switch", &local], dir);
    }
    mutate(&["switch", "--track", &branch.name], dir)
}

pub fn create_branch(name: &str, dir: &str) -> OpResult {
    if !crate::ops::valid_ref(name) {
        return OpResult::fail("Invalid branch name.");
    }
    mutate(&["switch", "-c", name], dir)
}

pub fn stashes(dir: &str) -> Vec<Stash> {
    let Some(out) = read(&["stash", "list", "--format=%gd\t%gs"], dir) else { return vec![] };
    out.lines()
        .filter_map(|l| {
            let (r, s) = l.split_once('\t')?;
            let n = r.strip_prefix("stash@{")?.strip_suffix('}')?.parse().ok()?;
            Some(Stash { index: n, subject: s.into() })
        })
        .collect()
}

fn checked_paths(paths: &[String]) -> Option<Vec<&str>> {
    paths
        .iter()
        .map(|p| (!p.starts_with('-') && !p.contains("..") && !hearth_core::paths::looks_absolute(p)).then_some(p.as_str()))
        .collect()
}

pub fn stage(paths: &[String], dir: &str) -> OpResult {
    let Some(p) = checked_paths(paths) else { return OpResult::fail("Invalid path.") };
    let mut a = vec!["add", "--"];
    a.extend(p);
    mutate(&a, dir)
}

pub fn stage_all(dir: &str) -> OpResult {
    mutate(&["add", "-A"], dir)
}

/// Takes paths out of the index; a newly added file becomes unversioned again. Before the
/// first commit there is no HEAD to restore from, so the paths are dropped from the index.
pub fn unstage(paths: &[String], dir: &str) -> OpResult {
    let Some(p) = checked_paths(paths) else { return OpResult::fail("Invalid path.") };
    let mut a = if has_head(dir) { vec!["restore", "--staged", "--"] } else { vec!["rm", "--cached", "-r", "-q", "--"] };
    a.extend(p);
    mutate(&a, dir)
}

pub fn unstage_all(dir: &str) -> OpResult {
    if has_head(dir) {
        mutate(&["restore", "--staged", "--", "."], dir)
    } else {
        mutate(&["rm", "--cached", "-r", "-q", "--ignore-unmatch", "--", "."], dir)
    }
}

fn has_head(dir: &str) -> bool {
    read(&["rev-parse", "--verify", "-q", "HEAD"], dir).is_some()
}

/// Throws away local changes of tracked files (index and working tree back to HEAD) and
/// deletes untracked ones.
pub fn discard(paths: &[String], untracked: &[String], dir: &str) -> OpResult {
    let mut out = OpResult { ok: true, output: String::new() };
    if !paths.is_empty() {
        let Some(p) = checked_paths(paths) else { return OpResult::fail("Invalid path.") };
        let mut a = vec!["restore", "--source=HEAD", "--staged", "--worktree", "--"];
        a.extend(p);
        out = mutate(&a, dir);
    }
    if out.ok && !untracked.is_empty() {
        let Some(p) = checked_paths(untracked) else { return OpResult::fail("Invalid path.") };
        let mut a = vec!["clean", "-f", "--"];
        a.extend(p);
        out = mutate(&a, dir);
    }
    out
}

/// Appends `patterns` to the repository's top-level `.gitignore` (created if missing), skipping
/// lines that are already there. Returns the file's path.
pub fn add_to_gitignore(patterns: &[String], dir: &str) -> Result<String, String> {
    let top = toplevel(dir).ok_or("Not a Git repository.")?;
    let path = Path::new(&top).join(".gitignore");
    let existing = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("Can't read .gitignore: {e}")),
    };
    let updated = with_ignore_patterns(&existing, patterns)?;
    if updated != existing {
        std::fs::write(&path, updated).map_err(|e| format!("Can't write .gitignore: {e}"))?;
    }
    Ok(path.to_string_lossy().into_owned())
}

/// `existing` with the missing `patterns` appended, one per line. One pattern per line only:
/// no line breaks, no NUL, not blank.
pub fn with_ignore_patterns(existing: &str, patterns: &[String]) -> Result<String, String> {
    if patterns.iter().any(|p| p.trim().is_empty() || p.contains(['\n', '\r', '\0'])) {
        return Err("Invalid .gitignore pattern.".into());
    }
    let present: std::collections::HashSet<&str> = existing.lines().map(str::trim_end).collect();
    let mut out = existing.to_string();
    let mut added = std::collections::HashSet::new();
    for p in patterns {
        if present.contains(p.as_str()) || !added.insert(p.as_str()) {
            continue;
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(p);
        out.push('\n');
    }
    Ok(out)
}

pub fn show(commit: &str, dir: &str) -> String {
    if !commit.chars().all(|c| c.is_ascii_hexdigit()) || commit.is_empty() {
        return String::new();
    }
    read(&["show", "--stat", "--patch", "--format=fuller", "--end-of-options", commit, "--"], dir).unwrap_or_default()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub hash: String,
    pub subject: String,
    pub author: String,
    pub date: String,
    pub refs: String,
}

pub fn log(r#ref: &str, limit: u32, dir: &str) -> Vec<Commit> {
    if r#ref != "HEAD" && r#ref != "--all" && !crate::ops::valid_ref(r#ref) {
        return vec![];
    }
    let n = limit.min(2000).to_string();
    let fmt = "--format=%h%x09%an%x09%cr%x09%D%x09%s";
    let args: Vec<&str> = if r#ref == "--all" {
        vec!["log", fmt, "-n", &n, "--all"]
    } else {
        vec!["log", fmt, "-n", &n, "--end-of-options", r#ref, "--"]
    };
    let Some(out) = read(&args, dir) else { return vec![] };
    out.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.splitn(5, '\t').collect();
            (f.len() == 5).then(|| Commit {
                hash: f[0].into(),
                author: f[1].into(),
                date: f[2].into(),
                refs: f[3].into(),
                subject: f[4].into(),
            })
        })
        .collect()
}

pub fn stash_diff(index: u32, dir: &str) -> String {
    read(&["diff", &format!("stash@{{{index}}}^1"), &format!("stash@{{{index}}}"), "--"], dir).unwrap_or_default()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlameLine {
    pub line: u32,
    pub hash: String,
    pub author: String,
    pub time: i64,
    pub summary: String,
}

/// IntelliJ's "Annotate with Git Blame".
pub fn blame(path: &str, dir: &str) -> Vec<BlameLine> {
    if path.contains("..") || hearth_core::paths::looks_absolute(path) || path.starts_with('-') {
        return vec![];
    }
    let Some(out) = read(&["blame", "--line-porcelain", "--", path], dir) else { return vec![] };
    let mut lines = vec![];
    let mut cur: Option<BlameLine> = None;
    for l in out.lines() {
        if l.starts_with('\t') {
            if let Some(b) = cur.take() {
                lines.push(b);
            }
            continue;
        }
        let mut parts = l.splitn(2, ' ');
        let head = parts.next().unwrap_or("");
        let rest = parts.next().unwrap_or("");
        if head.len() == 40 && head.chars().all(|c| c.is_ascii_hexdigit()) {
            let line = rest.split(' ').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0);
            cur = Some(BlameLine { line, hash: head[..8].into(), author: String::new(), time: 0, summary: String::new() });
        } else if let Some(b) = cur.as_mut() {
            match head {
                "author" => b.author = rest.into(),
                "author-time" => b.time = rest.parse().unwrap_or(0),
                "summary" => b.summary = rest.into(),
                _ => {}
            }
        }
    }
    lines
}

/// Suggested folder name for a clone URL ("git@host:group/my-repo.git" → "my-repo").
pub fn repo_name(url: &str) -> String {
    let mut s = url.trim().trim_end_matches('/').to_string();
    if s.ends_with(".git") {
        s.truncate(s.len() - 4);
    }
    s.rsplit(['/', ':']).next().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_git() -> String {
        if cfg!(windows) { windows_git() } else { "/usr/bin/git".into() }
    }

    #[test]
    fn branch_header() {
        let mut s = Snapshot::default();
        parse_branch("main...origin/main [ahead 2, behind 1]", &mut s);
        assert_eq!((s.branch.as_str(), s.upstream.as_deref(), s.ahead, s.behind), ("main", Some("origin/main"), 2, 1));
        let mut s = Snapshot::default();
        parse_branch("No commits yet on dev", &mut s);
        assert_eq!(s.branch, "dev");
    }

    #[test]
    fn change_codes() {
        let c = FileChange::new("a".into(), "MM".into());
        assert!(c.staged && c.unstaged);
        let u = FileChange::new("a".into(), "??".into());
        assert!(!u.staged && u.unstaged && u.marker == "U");
        assert!(FileChange::new("a".into(), "UU".into()).conflict);
    }

    #[test]
    fn overrides() {
        let keys = vec!["filter.lfs.required".into(), "credential.https://x.helper".into(), "user.name".into()];
        let o = network_overrides_for_keys(&keys);
        assert_eq!(o, vec!["-c", "credential.https://x.helper=", "-c", "filter.lfs.required=false"]);
    }

    #[test]
    fn hosts_and_names() {
        assert_eq!(host_of("git@gitlab.com:g/r.git").as_deref(), Some("gitlab.com"));
        assert_eq!(host_of("https://github.com/a/b").as_deref(), Some("github.com"));
        assert_eq!(repo_name("git@host:group/my-repo.git"), "my-repo");
    }

    #[test]
    fn reads_this_repository() {
        let dir = env!("CARGO_MANIFEST_DIR");
        let s = snapshot(dir);
        assert!(s.is_repo, "hardened host git should read the Hearth repository");
        assert!(!s.branch.is_empty());
        assert!(!log("HEAD", 3, dir).is_empty());
    }

    #[test]
    fn read_args_are_restricted() {
        assert!(safe_read_arguments(&["push"]).is_none());
        assert!(safe_read_arguments(&["stash", "pop"]).is_none());
        assert!(safe_read_arguments(&["config", "user.name", "x"]).is_none());
        assert_eq!(safe_read_arguments(&["diff", "HEAD"]).unwrap(), vec!["diff", "--no-ext-diff", "--no-textconv", "HEAD"]);
    }

    #[test]
    fn ignored_files_leave_the_unversioned_list() {
        let repo = tempfile::tempdir().unwrap();
        let dir = hearth_core::paths::resolve(&repo.path().to_string_lossy());
        assert!(Command::new(test_git()).args(["init", "-q", &dir]).status().unwrap().success());
        std::fs::create_dir_all(format!("{dir}/$MAVEN_REPOSITORY$/org")).unwrap();
        std::fs::write(format!("{dir}/$MAVEN_REPOSITORY$/org/a.pom"), "x").unwrap();
        std::fs::write(format!("{dir}/.project"), "x").unwrap();
        std::fs::write(format!("{dir}/keep.txt"), "x").unwrap();
        assert_eq!(snapshot(&dir).changes.len(), 3);
        let file = add_to_gitignore(&["/$MAVEN_REPOSITORY$/".into(), "/.project".into()], &dir).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "/$MAVEN_REPOSITORY$/\n/.project\n");
        let left: Vec<String> = snapshot(&dir).changes.into_iter().map(|c| c.path).collect();
        assert_eq!(left, vec![".gitignore", "keep.txt"]);
    }

    #[test]
    fn unstaged_new_files_become_unversioned_again() {
        let repo = tempfile::tempdir().unwrap();
        let dir = hearth_core::paths::resolve(&repo.path().to_string_lossy());
        assert!(Command::new(test_git()).args(["init", "-q", &dir]).status().unwrap().success());
        let codes = || snapshot(&dir).changes.into_iter().map(|c| (c.path, c.code)).collect::<Vec<_>>();
        std::fs::write(format!("{dir}/a.txt"), "a").unwrap();
        std::fs::write(format!("{dir}/b.txt"), "b").unwrap();
        let both = vec!["a.txt".to_string(), "b.txt".to_string()];
        // Before the first commit there is no HEAD.
        assert!(stage(&both, &dir).ok);
        assert_eq!(codes(), vec![("a.txt".into(), "A ".into()), ("b.txt".into(), "A ".into())]);
        assert!(unstage(&both, &dir).ok);
        assert_eq!(codes(), vec![("a.txt".into(), "??".into()), ("b.txt".into(), "??".into())]);
        // After it, as usual.
        let git = |a: &[&str]| Command::new(test_git()).arg("-C").arg(&dir).args(a).status().unwrap().success();
        assert!(git(&["add", "a.txt"]) && git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "a"]));
        assert!(stage(&["b.txt".into()], &dir).ok);
        assert!(unstage(&["b.txt".into()], &dir).ok);
        assert_eq!(codes(), vec![("b.txt".into(), "??".into())]);
        assert!(std::fs::read_to_string(format!("{dir}/b.txt")).is_ok(), "the file itself stays");
    }

    #[test]
    fn gitignore_patterns_are_appended_once() {
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(with_ignore_patterns("", &p(&["/.project"])).unwrap(), "/.project\n");
        assert_eq!(with_ignore_patterns("target/", &p(&["/.project", "/.project"])).unwrap(), "target/\n/.project\n");
        assert_eq!(with_ignore_patterns("/.project\n", &p(&["/.project"])).unwrap(), "/.project\n");
        assert!(with_ignore_patterns("", &p(&["a\nb"])).is_err());
        assert!(with_ignore_patterns("", &p(&["  "])).is_err());
    }
}
