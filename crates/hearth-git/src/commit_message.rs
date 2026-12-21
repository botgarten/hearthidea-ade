//! "Generate" next to Commit: one tool-less run of an agent CLI in its sandbox (with its own
//! login) that gets the file list and the diff and answers with a commit message only.

use crate::host::{self, FileChange};
use hearth_core::{HearthError, HearthResult};
use hearth_sandbox::{AgentKind, AgentLaunchRequest};
use std::time::Duration;

pub const MAX_DIFF: usize = 20_000;
const NOISE: [&str; 12] = [
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "Cargo.lock",
    "Package.resolved",
    "go.sum",
    "poetry.lock",
    "Gemfile.lock",
    "composer.lock",
    "*.min.js",
    "*.min.css",
    "*.map",
];

pub fn is_noise(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    NOISE.iter().any(|p| if let Some(suffix) = p.strip_prefix('*') { name.ends_with(suffix) } else { name == *p })
}

pub struct Input {
    pub files: String,
    pub diff: String,
    pub truncated: bool,
    pub staged_only: bool,
    pub recent_subjects: Vec<String>,
}

pub fn input(root: &str, changes: &[FileChange]) -> Option<Input> {
    if changes.is_empty() {
        return None;
    }
    let staged_only = changes.iter().any(|c| c.staged);
    let selected: Vec<&FileChange> = changes.iter().filter(|c| !staged_only || c.staged).collect();
    let files = selected.iter().map(|c| format!("{} {}", c.code.trim(), c.path)).collect::<Vec<_>>().join("\n");
    let mut diff = String::new();
    for c in selected.iter().filter(|c| !is_noise(&c.path)) {
        diff.push_str(&host::diff(&c.path, root, c.code == "??", staged_only));
        if diff.len() > MAX_DIFF {
            break;
        }
    }
    let truncated = diff.len() > MAX_DIFF;
    if truncated {
        let mut cut = MAX_DIFF;
        while !diff.is_char_boundary(cut) {
            cut -= 1;
        }
        diff.truncate(cut);
    }
    let recent_subjects = host::log("HEAD", 10, root).into_iter().map(|c| c.subject).collect();
    Some(Input { files, diff, truncated, staged_only, recent_subjects })
}

pub fn prompt(i: &Input) -> String {
    let mut p = String::from(
        "Write a git commit message for the changes below.\n\nRules:\n\
- Output only the commit message itself: no explanations, no quotes, no Markdown code fences.\n\
- First line: a concise summary of at most 72 characters, in the imperative mood.\n\
- If the change needs more explanation, add a blank line and a short body (wrapped at 72 characters) that says what changed and why. Leave the body out for small, obvious changes.\n\
- Follow the language and conventions (prefixes, capitalization, style) of the recent commit messages if there are any; otherwise write in English.\n\
- Do not mention files or details that are not in the changes.\n",
    );
    if !i.recent_subjects.is_empty() {
        p.push_str("\nRecent commit messages of this repository:\n");
        p.push_str(&i.recent_subjects.iter().map(|s| format!("- {s}")).collect::<Vec<_>>().join("\n"));
        p.push('\n');
    }
    p.push_str(&format!("\n{}\n{}\n", if i.staged_only { "Changed files (staged):" } else { "Changed files:" }, i.files));
    p.push_str(&format!("\nDiff{}:\n{}", if i.truncated { " (cut off, too long)" } else { "" }, i.diff));
    p
}

const CLAUDE_SYSTEM: &str = "You write git commit messages. Reply with the commit message only.";

/// Arguments and stdin for a one-shot run.
pub fn arguments(kind: AgentKind, prompt: &str) -> Option<(Vec<String>, Option<String>)> {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    match kind {
        AgentKind::Claude => Some((
            s(&[
                "--print",
                "--output-format",
                "text",
                "--no-session-persistence",
                "--tools=",
                "--strict-mcp-config",
                "--model",
                "haiku",
                "--system-prompt",
                CLAUDE_SYSTEM,
            ]),
            Some(prompt.into()),
        )),
        AgentKind::Codex => {
            let mut a = s(&["exec", "--skip-git-repo-check", "--sandbox", "read-only", "--color", "never", "-c", "model_reasoning_effort=\"low\""]);
            a.push(prompt.into());
            Some((a, None))
        }
        AgentKind::Gemini => Some((vec!["--prompt".into(), prompt.into()], None)),
        // Archived so the one-shot run stays out of the session list; own server inside the sandbox.
        AgentKind::Opencode => {
            let mut a = s(&["run", "--archived", "--standalone"]);
            a.push(prompt.into());
            Some((a, None))
        }
        // Silent prompt mode prints only the answer; no tools, MCP servers or project instructions.
        AgentKind::Copilot => {
            let mut a = s(&[
                "--silent",
                "--no-ask-user",
                "--no-custom-instructions",
                "--disable-builtin-mcps",
                "--no-auto-update",
                "--no-color",
                "--available-tools=",
                "--prompt",
            ]);
            a.push(prompt.into());
            Some((a, None))
        }
        _ => None,
    }
}

pub fn clean(output: &str) -> String {
    let ansi = regex::Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]").unwrap();
    let mut text = ansi.replace_all(output, "").replace("\r\n", "\n").trim().to_string();
    if let Some(open) = text.find("```") {
        let after = &text[open + 3..];
        let body_start = after.find('\n').map(|i| i + 1).unwrap_or(after.len());
        let body = &after[body_start..];
        if let Some(close) = body.find("```") {
            text = body[..close].to_string();
        }
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if let Some(first) = lines.first() {
        let f = first.trim().to_lowercase();
        if f.ends_with(':') && f.contains("commit message") {
            lines.remove(0);
        }
    }
    text = lines.join("\n").trim().to_string();
    for q in ['"', '\'', '`'] {
        if text.chars().count() > 1 && text.starts_with(q) && text.ends_with(q) {
            text = text[1..text.len() - 1].trim().to_string();
        }
    }
    text
}

pub fn generate(kind: AgentKind, root: &str, changes: &[FileChange]) -> HearthResult<String> {
    let i = input(root, changes).ok_or_else(|| HearthError::invalid("There are no changes to describe."))?;
    let p = prompt(&i);
    let (args, stdin) =
        arguments(kind, &p).ok_or_else(|| HearthError::invalid("This agent can't write commit messages."))?;
    let run_id = format!("cmsg-{}", uuid_like());
    let launch = hearth_sandbox::manager::prepare_agent(AgentLaunchRequest {
        kind,
        run_id: &run_id,
        directory: root,
        arguments: args,
        status_hooks: false,
        journal: false,
        dark_background: None,
        plugin_dirs: vec![],
        plugin_domains: vec![],
    })?;
    let out = run_with_stdin(&launch, stdin.as_deref(), Duration::from_secs(180));
    let _ = std::fs::remove_dir_all(hearth_core::paths::run_dir(&run_id));
    let (code, text) = out;
    let msg = clean(&text);
    if code != Some(0) || msg.is_empty() {
        return Err(HearthError::invalid(format!(
            "{} could not write a message{}",
            kind.display_name(),
            if text.trim().is_empty() { ".".to_string() } else { format!(": {}", text.trim().chars().take(400).collect::<String>()) }
        )));
    }
    Ok(msg)
}

fn uuid_like() -> String {
    format!("{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos())
}

fn run_with_stdin(launch: &hearth_sandbox::Launch, stdin: Option<&str>, timeout: Duration) -> (Option<i32>, String) {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    // Pipes, also through the Windows sandbox helper.
    let launch = &launch.piped();
    let mut cmd = Command::new(&launch.executable);
    cmd.args(&launch.arguments)
        .env_clear()
        .envs(&launch.environment)
        .current_dir(&launch.directory)
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hearth_core::env::no_window(&mut cmd);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return (Some(-1), e.to_string()),
    };
    if let (Some(text), Some(mut s)) = (stdin, child.stdin.take()) {
        let text = text.to_string();
        std::thread::spawn(move || {
            let _ = s.write_all(text.as_bytes());
        });
    }
    let mut so = child.stdout.take();
    let h = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(o) = so.as_mut() {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let mut se = child.stderr.take();
    let h2 = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(o) = se.as_mut() {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let start = std::time::Instant::now();
    let code = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.code(),
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => break Some(-1),
        }
    };
    let out = h.join().unwrap_or_default();
    let err = h2.join().unwrap_or_default();
    (code, if code == Some(0) { out } else { format!("{out}{err}") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_output() {
        assert_eq!(clean("Commit message:\n```\nFix bug\n```"), "Fix bug");
        assert_eq!(clean("\"Add x\""), "Add x");
        assert_eq!(clean("\x1b[1mAdd y\x1b[0m"), "Add y");
    }

    #[test]
    fn copilot_runs_silent_and_without_tools() {
        let (args, stdin) = arguments(AgentKind::Copilot, "diff").unwrap();
        assert!(args.contains(&"--silent".to_string()) && args.contains(&"--available-tools=".to_string()));
        assert_eq!(args.last().map(String::as_str), Some("diff"));
        assert!(stdin.is_none());
    }

    #[test]
    fn opencode_runs_archived() {
        let (args, _) = arguments(AgentKind::Opencode, "diff").unwrap();
        assert_eq!(args, vec!["run", "--archived", "--standalone", "diff"]);
    }

    #[test]
    fn noise() {
        assert!(is_noise("web/package-lock.json"));
        assert!(is_noise("a.min.js"));
        assert!(!is_noise("src/main.rs"));
    }
}
