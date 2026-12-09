//! The environment GUI apps lack: the login shell's PATH and lookup of tools on it.

use once_cell::sync::Lazy;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// PATH of the user's login shell (GUI apps start with a minimal PATH), plus common tool folders.
pub static SEARCH_PATH: Lazy<Vec<String>> = Lazy::new(|| {
    let mut dirs: Vec<String> = Vec::new();
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    if let Ok(out) = Command::new(&shell)
        .args(["-l", "-c", "printf %s \"$PATH\""])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        dirs.extend(String::from_utf8_lossy(&out.stdout).split(':').map(str::to_string));
    }
    let home = crate::paths::home_str();
    for d in [
        "/opt/homebrew/bin".to_string(),
        "/usr/local/bin".into(),
        format!("{home}/.local/bin"),
        format!("{home}/.npm-global/bin"),
        format!("{home}/.bun/bin"),
        format!("{home}/.cargo/bin"),
        "/usr/bin".into(),
        "/bin".into(),
        "/usr/sbin".into(),
        "/sbin".into(),
    ] {
        dirs.push(d);
    }
    let mut seen = std::collections::HashSet::new();
    dirs.into_iter().filter(|d| !d.is_empty() && seen.insert(d.clone())).collect()
});

pub fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

/// First executable called `name` on the login shell's PATH.
pub fn which(name: &str) -> Option<PathBuf> {
    SEARCH_PATH.iter().map(|d| Path::new(d).join(name)).find(|p| is_executable(p))
}

pub fn path_value(extra_front: &[String]) -> String {
    extra_front.iter().chain(SEARCH_PATH.iter()).cloned().collect::<Vec<_>>().join(":")
}
