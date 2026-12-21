//! Status reporting from inside the sandbox: the agent appends one JSON line per event to
//! `<run>/events.jsonl` (the only Hearth path it may write); the app tails it.

use crate::{AgentKind, StatusSource};
use std::path::Path;

pub const CLAUDE_EVENTS: [&str; 8] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PermissionRequest",
    "Notification",
    "Stop",
    "SessionEnd",
];

/// Writes the hook script/settings and returns the extra agent arguments that enable them.
pub fn install(kind: AgentKind, run_dir: &Path) -> std::io::Result<Vec<String>> {
    let events = run_dir.join("events.jsonl");
    if !events.exists() {
        std::fs::write(&events, b"")?;
    }
    if cfg!(windows) {
        return install_windows(kind, run_dir);
    }
    match kind.status_source() {
        StatusSource::Hooks => {
            // Hook input is one JSON object on stdin; newlines only occur as whitespace.
            let script = run_dir.join("hook.sh");
            std::fs::write(
                &script,
                "#!/bin/sh\n{ /usr/bin/tr -d '\\n\\r'; echo; } >> \"$(dirname \"$0\")/events.jsonl\"\nexit 0\n",
            )?;
            let command = format!("/bin/sh '{}'", script.to_string_lossy());
            let mut hooks = serde_json::Map::new();
            for e in CLAUDE_EVENTS {
                hooks.insert(
                    e.into(),
                    serde_json::json!([{"hooks": [{"type": "command", "command": command, "timeout": 5}]}]),
                );
            }
            let settings = run_dir.join("claude-settings.json");
            std::fs::write(&settings, serde_json::to_vec_pretty(&serde_json::json!({ "hooks": hooks }))?)?;
            Ok(vec!["--settings".into(), settings.to_string_lossy().into_owned()])
        }
        StatusSource::Notify => {
            // Codex calls `notify` with the event JSON as the last argument after each turn.
            let script = run_dir.join("notify.sh");
            std::fs::write(
                &script,
                "#!/bin/sh\nprintf '%s' \"$1\" | /usr/bin/tr -d '\\n\\r' >> \"$(dirname \"$0\")/events.jsonl\"; echo >> \"$(dirname \"$0\")/events.jsonl\"\nexit 0\n",
            )?;
            Ok(vec!["-c".into(), format!("notify=[\"/bin/sh\",\"{}\"]", script.to_string_lossy())])
        }
        StatusSource::Terminal => Ok(vec![]),
    }
}

/// Windows: the helper copy in `<run>/bin` appends the event (`hearth-sandbox.exe event`), a
/// real `.exe`: Git Bash, which Claude Code would use for a shell command, cannot start inside
/// an AppContainer. Claude gets its settings inline: inside the container it cannot check the
/// parent folders of a settings file and refuses to read it.
fn install_windows(kind: AgentKind, run_dir: &Path) -> std::io::Result<Vec<String>> {
    if kind.status_source() == StatusSource::Terminal {
        return Ok(vec![]);
    }
    let exe = hearth_core::paths::to_slash(&crate::windows::install_run_helper(run_dir)?);
    Ok(windows_arguments(kind, &exe, run_dir))
}

fn windows_arguments(kind: AgentKind, exe: &str, run_dir: &Path) -> Vec<String> {
    match kind.status_source() {
        StatusSource::Hooks => {
            let mut hooks = serde_json::Map::new();
            for e in CLAUDE_EVENTS {
                hooks.insert(
                    e.into(),
                    serde_json::json!([{"hooks": [{"type": "command", "command": exe, "args": ["event"], "timeout": 5}]}]),
                );
            }
            let json = serde_json::json!({ "hooks": hooks }).to_string();
            // Only for looking at it.
            let _ = std::fs::write(run_dir.join("claude-settings.json"), &json);
            vec!["--settings".into(), json]
        }
        StatusSource::Notify => vec!["-c".into(), format!("notify={}", serde_json::json!([exe, "event"]))],
        StatusSource::Terminal => vec![],
    }
}

#[cfg(test)]
mod windows_tests {
    use super::*;

    #[test]
    fn windows_hooks_call_the_helper_without_a_shell() {
        let t = tempfile::tempdir().unwrap();
        let args = windows_arguments(AgentKind::Claude, "C:/h/bin/hearth-sandbox.exe", t.path());
        assert_eq!(args[0], "--settings");
        let v: serde_json::Value = serde_json::from_str(&args[1]).unwrap();
        assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["command"], "C:/h/bin/hearth-sandbox.exe");
        assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["args"][0], "event");
        let codex = windows_arguments(AgentKind::Codex, "C:/h/bin/hearth-sandbox.exe", t.path());
        assert_eq!(codex, vec!["-c", r#"notify=["C:/h/bin/hearth-sandbox.exe","event"]"#]);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn events(dir: &Path) -> Vec<serde_json::Value> {
        std::fs::read_to_string(dir.join("events.jsonl")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    #[test]
    fn claude_hooks_append_one_line_per_event() {
        let t = tempfile::tempdir().unwrap();
        let args = install(AgentKind::Claude, t.path()).unwrap();
        assert_eq!(args[0], "--settings");
        let settings: serde_json::Value = serde_json::from_slice(&std::fs::read(&args[1]).unwrap()).unwrap();
        for e in CLAUDE_EVENTS {
            assert!(settings["hooks"][e][0]["hooks"][0]["command"].as_str().unwrap().contains("hook.sh"), "{e}");
        }
        // Hook input may be pretty-printed: it still lands on one line.
        let mut child = std::process::Command::new("/bin/sh")
            .arg(t.path().join("hook.sh"))
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(b"{\n  \"hook_event_name\": \"Stop\"\n}\n").unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(events(t.path())[0]["hook_event_name"], "Stop");
    }

    #[test]
    fn codex_notify_appends_its_argument() {
        let t = tempfile::tempdir().unwrap();
        let args = install(AgentKind::Codex, t.path()).unwrap();
        assert_eq!(args[0], "-c");
        assert!(args[1].starts_with("notify=[\"/bin/sh\",") && args[1].contains("notify.sh"));
        let ok = std::process::Command::new("/bin/sh")
            .arg(t.path().join("notify.sh"))
            .arg("{\"type\":\"agent-turn-complete\"}")
            .status()
            .unwrap();
        assert!(ok.success());
        assert_eq!(events(t.path())[0]["type"], "agent-turn-complete");
    }

    #[test]
    fn terminal_agents_need_no_arguments() {
        let t = tempfile::tempdir().unwrap();
        assert!(install(AgentKind::Gemini, t.path()).unwrap().is_empty());
        assert!(t.path().join("events.jsonl").is_file());
    }
}
