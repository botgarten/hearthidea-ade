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
