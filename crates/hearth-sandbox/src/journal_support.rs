//! `hearth-journal`: the helper the agent calls inside the sandbox to record steps,
//! decisions and questions, and the instruction that tells it how.

use crate::AgentKind;
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "journal.jsonl";

pub fn path(run_dir: &Path) -> PathBuf {
    run_dir.join(FILE_NAME)
}

/// POSIX shell script; builds JSON lines with `printf`. Several entries per call, separated by
/// `+` (every call is a tool call of the agent, so batching keeps the journal cheap). Entries
/// are only written when the whole call is valid.
pub const HELPER_SCRIPT: &str = r#"#!/bin/sh
# hearth-journal step|decision|question <id> [--parent ID] [--title T] [--status S] [--why T] [--rejected T]... [--answer T] [+ <next entry>]...
# Records progress for the Hearth session overview.
file="${HEARTH_JOURNAL:?not inside a Hearth session}"
usage() { echo "usage: hearth-journal step|decision|question <id> [options] [+ step|decision|question <id> [options]]..." >&2; exit 2; }
esc() { printf '%s' "$1" | /usr/bin/sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' | /usr/bin/tr '\n\r\t' '   '; }
nl='
'
out=""
[ $# -gt 0 ] || usage
while [ $# -gt 0 ]; do
  type="$1"; id="$2"
  case "$type" in step|decision|question) ;; *) usage ;; esac
  [ -n "$id" ] && [ "$id" != "+" ] || { echo "missing id" >&2; exit 2; }
  shift 2
  json="{\"t\":\"$type\",\"id\":\"$(esc "$id")\""
  rejected=""
  while [ $# -gt 0 ] && [ "$1" != "+" ]; do
    [ $# -gt 1 ] || { echo "missing value for $1" >&2; exit 2; }
    case "$1" in
      --parent) json="$json,\"parent\":\"$(esc "$2")\"" ;;
      --title) json="$json,\"title\":\"$(esc "$2")\"" ;;
      --status) json="$json,\"status\":\"$(esc "$2")\"" ;;
      --why) json="$json,\"why\":\"$(esc "$2")\"" ;;
      --answer) json="$json,\"answer\":\"$(esc "$2")\"" ;;
      --rejected) rejected="$rejected${rejected:+,}\"$(esc "$2")\"" ;;
      *) echo "unknown option $1" >&2; exit 2 ;;
    esac
    shift 2
  done
  [ $# -eq 0 ] || shift
  [ -z "$rejected" ] || json="$json,\"rejected\":[$rejected]"
  out="$out$json}$nl"
done
printf '%s' "$out" >> "$file"
"#;

pub const INSTRUCTION: &str = "Hearth shows the user a tree of your work so they do not have to read all your output. \
Record it with the shell command `hearth-journal` (already on PATH). Every call costs a tool call, so batch: \
join several entries in one call with ` + `, record the whole plan in one call at the start, and combine \
status changes with the next real command instead of calling it after every small step. \
Entries: `step <id> --parent <id> --title \"…\" --status planned|running|done|blocked`, \
`decision <id> --parent <step-id> --title \"…\" --why \"…\" --rejected \"alternative\"` (only for real choices between options), \
`question <id> --parent <id> --title \"…\" [--answer \"…\"]`. \
Example: `hearth-journal step s1 --status done + step s2 --status running`. \
Use short unique ids (s1, s2, d1, q1). Repeat an id to update it. Keep titles under 80 characters. \
If the user tells you they revoked an entry, undo the dependent work and record the replacement.";

/// Installs the helper into the run folder and returns the folder to put on PATH.
/// Windows: `hearth-journal.cmd` calls the sandbox helper (`hearth-sandbox.exe journal`).
pub fn install(run_dir: &Path) -> std::io::Result<PathBuf> {
    #[cfg(windows)]
    let bin = crate::windows::install_journal(run_dir)?;
    #[cfg(not(windows))]
    let bin = {
        use std::os::unix::fs::PermissionsExt;
        let bin = run_dir.join("bin");
        std::fs::create_dir_all(&bin)?;
        let script = bin.join("hearth-journal");
        std::fs::write(&script, HELPER_SCRIPT)?;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))?;
        bin
    };
    let journal = path(run_dir);
    if !journal.exists() {
        std::fs::write(&journal, b"")?;
    }
    Ok(bin)
}

/// Agent arguments that hand the instruction over as system/developer prompt.
pub fn arguments(kind: AgentKind) -> Vec<String> {
    match kind {
        AgentKind::Claude => vec!["--append-system-prompt".into(), INSTRUCTION.into()],
        // A JSON string is a valid TOML basic string.
        AgentKind::Codex => vec![
            "-c".into(),
            format!("developer_instructions={}", serde_json::to_string(INSTRUCTION).unwrap_or_default()),
        ],
        _ => vec![],
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn helper_writes_batched_json_lines() {
        let dir = tempfile::tempdir().unwrap();
        let bin = install(dir.path()).unwrap();
        let out = Command::new(bin.join("hearth-journal"))
            .args(["step", "s1", "--title", "Say \"hi\"", "--status", "done", "+", "decision", "d1", "--rejected", "a", "--rejected", "b"])
            .env("HEARTH_JOURNAL", path(dir.path()))
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let text = std::fs::read_to_string(path(dir.path())).unwrap();
        let lines: Vec<serde_json::Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["title"], "Say \"hi\"");
        assert_eq!(lines[1]["rejected"], serde_json::json!(["a", "b"]));
    }

    #[test]
    fn invalid_call_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let bin = install(dir.path()).unwrap();
        let out = Command::new(bin.join("hearth-journal"))
            .args(["step", "s1", "+", "bogus", "x"])
            .env("HEARTH_JOURNAL", path(dir.path()))
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert_eq!(std::fs::read_to_string(path(dir.path())).unwrap(), "");
    }
}
