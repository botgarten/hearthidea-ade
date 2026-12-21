//! The Windows sandbox: `hearth-sandbox.exe` (native/hearth-sandbox/Program.cs) starts the
//! process as a Windows AppContainer inside a job object. No WSL, no admin rights.
//!
//! A container belongs to one project folder; its grants are ACL entries on folders. They are
//! shared by every sandboxed process of that project (sessions, builds, Git), counted by a
//! lease and removed when the last one ends. The grants in use are also written to a state
//! file, so a crash's leftovers are undone at the next start.
//!
//! The rules are pure functions, so they are tested on every platform.

use crate::policy::SandboxPolicy;
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const HELPER_NAME: &str = "hearth-sandbox.exe";

/// The helper: `HEARTH_SANDBOX_HELPER`, next to the executable (installed app), then a
/// development checkout's `Vendor/hearth-sandbox` (scripts/build-sandbox-helper.cjs).
pub fn helper_path() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = vec![];
    if let Ok(p) = std::env::var("HEARTH_SANDBOX_HELPER") {
        candidates.push(p.into());
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(Path::to_path_buf);
        if let Some(d) = &dir {
            candidates.push(d.join(HELPER_NAME));
            candidates.push(d.join("resources").join(HELPER_NAME));
        }
        for _ in 0..7 {
            let Some(d) = dir.clone() else { break };
            candidates.push(d.join("Vendor/hearth-sandbox").join(HELPER_NAME));
            dir = d.parent().map(Path::to_path_buf);
        }
    }
    candidates.into_iter().find(|p| p.is_file()).map(|p| PathBuf::from(hearth_core::paths::to_slash(&hearth_core::paths::normalize(&p))))
}

/// Container name per project folder: one project cannot see another's grants.
pub fn container_name(directory: &str) -> String {
    let norm = directory.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let digest = Sha256::digest(norm.as_bytes());
    format!("p{}", &hex::encode(digest)[..16])
}

/// Quotes one argument for a Windows command line (CommandLineToArgvW rules).
pub fn quote_arg(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '\n', '"']) {
        return a.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0;
    for ch in a.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(ch);
                backslashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

/// Splits a command line as CommandLineToArgvW does (the inverse of `quote_arg`).
pub fn split_command_line(line: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut has = false;
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            let start = i;
            while i < chars.len() && chars[i] == '\\' {
                i += 1;
            }
            let n = i - start;
            if i < chars.len() && chars[i] == '"' {
                cur.push_str(&"\\".repeat(n / 2));
                if n % 2 == 1 {
                    cur.push('"');
                    i += 1;
                }
            } else {
                cur.push_str(&"\\".repeat(n));
            }
            has = true;
            continue;
        }
        match c {
            '"' => {
                in_quotes = !in_quotes;
                has = true;
            }
            ' ' | '\t' if !in_quotes => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            _ => {
                cur.push(c);
                has = true;
            }
        }
        i += 1;
    }
    if has {
        out.push(cur);
    }
    out
}

/// The command line inside helper arguments (`--cmd64`), split into words.
pub fn inner_arguments(helper_args: &[String]) -> Option<Vec<String>> {
    use base64::Engine;
    let i = helper_args.iter().position(|a| a == "--cmd64")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(helper_args.get(i + 1)?).ok()?;
    Some(split_command_line(&String::from_utf8(bytes).ok()?))
}

fn is_script(executable: &str) -> bool {
    let low = executable.to_lowercase();
    low.ends_with(".cmd") || low.ends_with(".bat")
}

/// An npm/pnpm/bun shim (`claude.cmd`) as the Node script it starts: `(node, [script])`.
/// Running the script directly keeps arguments away from cmd.exe, which would read `|`, `&`
/// or `%` in a quoted prompt as its own syntax.
pub fn resolve_shim(shim: &Path) -> Option<(String, Vec<String>)> {
    let text = std::fs::read_to_string(shim).ok()?;
    let dir = shim.parent()?;
    // cmd-shim: `"%_prog%"  "%dp0%\node_modules\@x\y\cli.js" %*`
    let start = text.find("\"%dp0%\\")?;
    let rest = &text[start + 7..];
    let end = rest.find('"')?;
    let rel = &rest[..end];
    if !rel.to_lowercase().ends_with(".js") && !rel.to_lowercase().ends_with(".mjs") && !rel.to_lowercase().ends_with(".cjs") {
        return None;
    }
    let script = dir.join(rel.replace('\\', "/"));
    if !script.is_file() {
        return None;
    }
    let local_node = dir.join("node.exe");
    let node = if local_node.is_file() { local_node } else { hearth_core::env::which("node")? };
    Some((hearth_core::paths::to_slash(&node), vec![hearth_core::paths::to_slash(&script)]))
}

/// The program and arguments to start `executable`: shims become `node script`, other
/// batch files go through cmd.exe (the caller builds one command line).
pub fn program_and_arguments(executable: &str, args: Vec<String>) -> (String, Vec<String>) {
    if is_script(executable) {
        if let Some((node, mut front)) = resolve_shim(Path::new(executable)) {
            front.extend(args);
            return (node, front);
        }
    }
    (executable.to_string(), args)
}

/// One command line for CreateProcess. Batch files need cmd.exe.
pub fn command_line(executable: &str, args: &[String]) -> String {
    let parts: Vec<String> = std::iter::once(quote_arg(executable)).chain(args.iter().map(|a| quote_arg(a))).collect();
    if is_script(executable) {
        format!("{} /d /s /c \"{}\"", quote_arg(&cmd_exe()), parts.join(" "))
    } else {
        parts.join(" ")
    }
}

/// cmd.exe, with backslashes: it reads `/` in its own command line (its path included) as
/// switches.
pub fn cmd_exe() -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    format!(r"{}\System32\cmd.exe", root.replace('/', "\\"))
}

/// Folders under the user's profile that hold tools on PATH (Node, npm globals, ...): read-only
/// for the sandbox. System folders are readable by every AppContainer already.
pub fn runtime_folders(search_path: &[String], home: &str) -> Vec<String> {
    let profile = home.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let mut out: Vec<String> = vec![];
    for dir in search_path {
        let abs = dir.replace('\\', "/").trim_end_matches('/').to_string();
        let low = abs.to_lowercase();
        if !low.starts_with(&format!("{profile}/")) {
            continue;
        }
        let secret = ["/.ssh", "/.gnupg", "/.aws", "/.azure", "/.kube"].iter().any(|s| low.contains(&format!("{s}/")) || low.ends_with(s));
        if secret || !Path::new(&abs).is_dir() || out.iter().any(|o| o.to_lowercase() == low) {
            continue;
        }
        out.push(abs);
    }
    out
}

/// The sandbox's private profile: an AppContainer cannot use the real one.
pub fn private_environment(home: &str) -> BTreeMap<String, String> {
    let h = home.trim_end_matches('/');
    BTreeMap::from([
        ("HOME".into(), h.to_string()),
        ("USERPROFILE".into(), h.to_string()),
        ("APPDATA".into(), format!("{h}/AppData/Roaming")),
        ("LOCALAPPDATA".into(), format!("{h}/AppData/Local")),
        ("TEMP".into(), format!("{h}/Temp")),
        ("TMP".into(), format!("{h}/Temp")),
        ("npm_config_cache".into(), format!("{h}/npm-cache")),
        ("npm_config_update_notifier".into(), "false".into()),
        // An AppContainer cannot lstat the parents of the project (C:\ and friends). Node
        // resolves modules with realpath, which stats every parent: off inside the sandbox.
        ("NODE_PRESERVE_SYMLINKS".into(), "1".into()),
        ("NODE_PRESERVE_SYMLINKS_MAIN".into(), "1".into()),
    ])
}

/// Creates the folders of a private profile.
pub fn prepare_private_home(home: &str) -> std::io::Result<()> {
    for sub in ["", "Temp", "npm-cache", "AppData/Roaming", "AppData/Local"] {
        std::fs::create_dir_all(Path::new(home).join(sub))?;
    }
    Ok(())
}

/// What one launch grants.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Grants {
    pub container: String,
    pub read_write: Vec<String>,
    pub read: Vec<String>,
    pub deny_write: Vec<String>,
    pub exclude: Vec<String>,
}

impl Grants {
    /// The policy's folders that exist (the helper refuses missing paths) plus the extras.
    pub fn from_policy(policy: &SandboxPolicy, workdir: &str, run_dir: &str, runtime: Vec<String>, exclude: Vec<String>) -> Grants {
        let exists = |p: &String| Path::new(p).exists();
        let mut read_write = vec![workdir.to_string(), run_dir.to_string()];
        read_write.extend(policy.read_write.iter().filter(|p| exists(p)).cloned());
        let mut read = runtime;
        read.extend(policy.read.iter().chain(policy.read_files.iter()).filter(|p| exists(p)).cloned());
        let mut deny_write = vec![format!("{workdir}/.git/hooks")];
        deny_write.extend(policy.write_protected_folders.iter().cloned());
        Grants {
            container: container_name(workdir),
            read_write: unique(read_write),
            read: unique(read),
            deny_write: unique(deny_write),
            exclude: unique(exclude),
        }
    }

    fn grant_args(&self) -> Vec<String> {
        let mut a = vec!["--name".to_string(), self.container.clone()];
        for (flag, list) in [("--rw", &self.read_write), ("--ro", &self.read), ("--deny-write", &self.deny_write), ("--exclude", &self.exclude)] {
            for p in list {
                a.push(flag.into());
                a.push(p.clone());
            }
        }
        a
    }

    /// Helper arguments that start `command_line` with these grants.
    pub fn launch_args(&self, network: bool, cwd: &str, command_line: &str, pipes: bool) -> Vec<String> {
        use base64::Engine;
        let mut a = self.grant_args();
        a.extend(["--net".into(), if network { "internet" } else { "none" }.into(), "--cwd".into(), cwd.into()]);
        if pipes {
            a.push("--pipes".into());
        }
        a.push("--cmd64".into());
        a.push(base64::engine::general_purpose::STANDARD.encode(command_line.as_bytes()));
        a
    }

    /// Helper arguments that remove these grants again.
    pub fn revoke_args(&self) -> Vec<String> {
        let mut a = self.grant_args();
        a.push("--revoke".into());
        a
    }
}

fn unique(values: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    values.into_iter().filter(|v| !v.is_empty() && seen.insert(v.replace('\\', "/").to_lowercase())).collect()
}

/// Folders of the running app inside the project: the container is kept out of them (a
/// development build of Hearth inside the folder an agent works on).
pub fn app_folders(project: &str) -> Vec<String> {
    let Ok(exe) = std::env::current_exe() else { return vec![] };
    let Some(dir) = exe.parent() else { return vec![] };
    let dir = hearth_core::paths::to_slash(dir);
    if hearth_core::paths::is_inside(&dir, project) { vec![dir] } else { vec![] }
}

// ---- Leases ----

#[derive(Default)]
struct Entry {
    count: usize,
    revokes: BTreeMap<String, Vec<String>>,
}

#[derive(Default)]
struct Registry {
    projects: BTreeMap<String, Entry>,
}

static REGISTRY: once_cell::sync::Lazy<Mutex<Registry>> = once_cell::sync::Lazy::new(Default::default);

fn state_file() -> PathBuf {
    hearth_core::paths::support_dir().join("sandbox-grants.json")
}

#[derive(serde::Serialize, serde::Deserialize)]
struct State {
    pid: u32,
    helper: String,
    items: Vec<Vec<String>>,
}

fn persist(reg: &Registry) {
    let Some(helper) = helper_path() else { return };
    let items: Vec<Vec<String>> = reg.projects.values().flat_map(|e| e.revokes.values().cloned()).collect();
    let file = state_file();
    if items.is_empty() {
        let _ = std::fs::remove_file(&file);
        return;
    }
    let state = State { pid: std::process::id(), helper: hearth_core::paths::to_slash(&helper), items };
    if let Ok(data) = serde_json::to_vec(&state) {
        let _ = std::fs::create_dir_all(hearth_core::paths::support_dir());
        let _ = std::fs::write(file, data);
    }
}

fn run_helper(args: &[String]) {
    let Some(helper) = helper_path() else { return };
    let mut cmd = std::process::Command::new(helper);
    cmd.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    hearth_core::env::no_window(&mut cmd);
    let _ = cmd.status();
}

/// One sandboxed process's claim on its project's grants. Keep it as long as the process
/// runs; the grants go when the last lease of the project is dropped.
pub struct Lease {
    key: String,
}

impl std::fmt::Debug for Lease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Lease({})", self.key)
    }
}

/// Takes a lease on the project and remembers how to undo this launch's grants.
pub fn acquire(grants: &Grants) -> Arc<Lease> {
    let key = grants.container.clone();
    let mut reg = REGISTRY.lock();
    let entry = reg.projects.entry(key.clone()).or_default();
    entry.count += 1;
    let revoke = grants.revoke_args();
    entry.revokes.insert(revoke.join("\u{0}"), revoke);
    persist(&reg);
    Arc::new(Lease { key })
}

impl Drop for Lease {
    fn drop(&mut self) {
        let revokes = {
            let mut reg = REGISTRY.lock();
            let Some(entry) = reg.projects.get_mut(&self.key) else { return };
            entry.count = entry.count.saturating_sub(1);
            if entry.count > 0 {
                return;
            }
            let entry = reg.projects.remove(&self.key).unwrap_or_default();
            persist(&reg);
            entry.revokes
        };
        // Off the caller's thread: the helper waits for the grant lock of other starts.
        std::thread::spawn(move || {
            for args in revokes.values() {
                run_helper(args);
            }
        });
    }
}

/// App exit: undo every grant now.
pub fn release_all() {
    let all: Vec<Vec<String>> = {
        let mut reg = REGISTRY.lock();
        let all = reg.projects.values().flat_map(|e| e.revokes.values().cloned()).collect();
        reg.projects.clear();
        persist(&reg);
        all
    };
    for args in &all {
        run_helper(args);
    }
}

/// App start: undo grants an earlier run left behind (crash, kill, power loss). Another
/// running Hearth may still use its grants: only a dead owner's are undone.
pub fn recover() -> usize {
    let file = state_file();
    let Ok(data) = std::fs::read(&file) else { return 0 };
    let Ok(state) = serde_json::from_slice::<State>(&data) else {
        let _ = std::fs::remove_file(&file);
        return 0;
    };
    if state.pid != std::process::id() && process_alive(state.pid) {
        return 0;
    }
    let mut n = 0;
    for args in state.items.iter().filter(|a| a.last().map(String::as_str) == Some("--revoke") && a.first().map(String::as_str) == Some("--name")) {
        run_helper(args);
        n += 1;
    }
    let _ = std::fs::remove_file(&file);
    n
}

fn process_alive(pid: u32) -> bool {
    let mut cmd = std::process::Command::new("tasklist");
    cmd.args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"]);
    hearth_core::env::no_window(&mut cmd);
    cmd.output().map(|o| String::from_utf8_lossy(&o.stdout).contains(&format!("\"{pid}\""))).unwrap_or(false)
}

// ---- Helper copies in the run folder (status events, journal) ----

/// Copies the helper into `<run>/bin` (the only Hearth folder the sandbox can reach) and
/// returns its path. It writes status events to `<run>/events.jsonl` (`hearth-sandbox event`).
pub fn install_run_helper(run_dir: &Path) -> std::io::Result<PathBuf> {
    let bin = run_dir.join("bin");
    std::fs::create_dir_all(&bin)?;
    let exe = bin.join(HELPER_NAME);
    if !exe.is_file() {
        let helper = helper_path().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "hearth-sandbox.exe was not found"))?;
        std::fs::copy(helper, &exe)?;
    }
    Ok(exe)
}

/// `hearth-journal` for cmd.exe and for Git Bash (which does not run `.cmd` by bare name).
pub fn install_journal(run_dir: &Path) -> std::io::Result<PathBuf> {
    install_run_helper(run_dir)?;
    let bin = run_dir.join("bin");
    std::fs::write(bin.join("hearth-journal.cmd"), "@\"%~dp0hearth-sandbox.exe\" journal %*\r\n")?;
    std::fs::write(bin.join("hearth-journal"), "#!/bin/sh\nexec \"$(dirname \"$0\")/hearth-sandbox.exe\" journal \"$@\"\n")?;
    Ok(bin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_per_project_ignores_case_and_separators() {
        assert_eq!(container_name("C:/Users/u/p"), container_name(r"c:\users\U\P\"));
        assert_ne!(container_name("C:/Users/u/p"), container_name("C:/Users/u/q"));
        assert!(container_name("x").starts_with('p') && container_name("x").len() == 17);
    }

    #[test]
    fn quoting_follows_commandlinetoargvw() {
        assert_eq!(quote_arg("abc"), "abc");
        assert_eq!(quote_arg(""), "\"\"");
        assert_eq!(quote_arg("a b"), "\"a b\"");
        assert_eq!(quote_arg(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote_arg(r"C:\dir with space\"), r#""C:\dir with space\\""#);
    }

    #[test]
    fn split_undoes_quote() {
        let words = ["plain", "a b", r#"say "hi""#, r"C:\dir with space\", "", r"x\\y", "{\"hooks\":{}}"];
        let line = words.iter().map(|w| quote_arg(w)).collect::<Vec<_>>().join(" ");
        assert_eq!(split_command_line(&line), words);
        let args = Grants::default().launch_args(false, "C:/p", &line, false);
        assert_eq!(inner_arguments(&args).unwrap(), words);
    }

    #[test]
    fn batch_files_go_through_cmd() {
        let line = command_line("C:/x/tool.cmd", &["a b".into()]);
        assert!(line.contains("cmd.exe\" /d /s /c \"") || line.contains("cmd.exe /d /s /c \""), "{line}");
        assert!(line.ends_with("C:/x/tool.cmd \"a b\"\""));
        assert_eq!(command_line("C:/x/tool.exe", &["-v".into()]), "C:/x/tool.exe -v");
    }

    #[test]
    fn npm_shims_run_their_script_with_node() {
        let t = tempfile::tempdir().unwrap();
        let script = t.path().join("node_modules/@anthropic-ai/claude-code/cli.js");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "").unwrap();
        std::fs::write(t.path().join("node.exe"), "").unwrap();
        let shim = t.path().join("claude.cmd");
        std::fs::write(&shim, "@ECHO off\r\nGOTO start\r\n:start\r\n\"%_prog%\"  \"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\cli.js\" %*\r\n").unwrap();
        let (node, args) = resolve_shim(&shim).unwrap();
        assert!(node.ends_with("node.exe"));
        assert!(args[0].ends_with("node_modules/@anthropic-ai/claude-code/cli.js"));
        let (exe, all) = program_and_arguments(&shim.to_string_lossy(), vec!["--resume".into()]);
        assert_eq!((exe.ends_with("node.exe"), all.len()), (true, 2));
    }

    #[test]
    fn runtime_folders_are_tool_folders_inside_the_profile() {
        let t = tempfile::tempdir().unwrap();
        let home = hearth_core::paths::to_slash(t.path());
        for d in ["npm", ".ssh/bin", "tools"] {
            std::fs::create_dir_all(t.path().join(d)).unwrap();
        }
        let path = vec![format!("{home}/npm"), format!("{home}/.ssh/bin"), format!("{home}/missing"), "C:/Windows".into(), home.clone(), format!("{home}/NPM")];
        assert_eq!(runtime_folders(&path, &home), vec![format!("{home}/npm")]);
    }

    #[test]
    fn grants_cover_the_project_and_protect_hooks() {
        let t = tempfile::tempdir().unwrap();
        let root = hearth_core::paths::to_slash(t.path());
        std::fs::create_dir_all(t.path().join("agent")).unwrap();
        let policy = SandboxPolicy { read_write: vec![format!("{root}/agent"), format!("{root}/gone")], ..Default::default() };
        let g = Grants::from_policy(&policy, &format!("{root}/p"), &format!("{root}/run"), vec![], vec![]);
        assert_eq!(g.read_write, vec![format!("{root}/p"), format!("{root}/run"), format!("{root}/agent")]);
        assert_eq!(g.deny_write, vec![format!("{root}/p/.git/hooks")]);
        let args = g.launch_args(true, &format!("{root}/p"), "cmd.exe /d", false);
        assert_eq!(&args[..2], ["--name", g.container.as_str()]);
        assert!(args.windows(2).any(|w| w == ["--net", "internet"]));
        let revoke = g.revoke_args();
        assert_eq!(revoke.last().unwrap(), "--revoke");
        assert!(!revoke.contains(&"--cmd64".to_string()));
    }
}
