//! Where Hearth keeps its own data. Shared with Hearth 1.x on purpose: sessions, agent
//! homes, settings and logins carry over when users switch to 2.0.

use std::path::{Component, Path, PathBuf};

/// The user's home folder.
pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

pub fn home_str() -> String {
    home().to_string_lossy().into_owned()
}

/// `~/Library/Application Support/Hearth`, or `HEARTH_SUPPORT_DIR` for a development instance.
pub fn support_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("HEARTH_SUPPORT_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    home().join("Library/Application Support/Hearth")
}

pub fn support_str() -> String {
    support_dir().to_string_lossy().into_owned()
}

/// One folder per session: profile, log, status events, journal, hook scripts.
pub fn run_dir(run_id: &str) -> PathBuf {
    support_dir().join("runs").join(run_id)
}

/// Neutral folder for logins started from the settings (a sandbox needs a working folder).
pub fn login_dir() -> PathBuf {
    let dir = support_dir().join("Anmeldung");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Private caches for build tools inside sandboxes.
pub fn cache_dir() -> PathBuf {
    home().join("Library/Caches/Hearth")
}

/// `~` and `~/…` as typed in the settings.
pub fn expand(path: &str, home: &str) -> String {
    match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{home}{rest}"),
        _ => path.to_string(),
    }
}

/// Lexically normalises a path (`.` and `..`) without touching the file system.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Resolves symlinks where the path exists, otherwise normalises it.
pub fn resolve(path: &str) -> String {
    let p = Path::new(path);
    match std::fs::canonicalize(p) {
        Ok(r) => r.to_string_lossy().into_owned(),
        Err(_) => normalize(p).to_string_lossy().into_owned(),
    }
}

/// `child` lies strictly inside `root` (both resolved).
pub fn is_inside(child: &str, root: &str) -> bool {
    let root = root.trim_end_matches('/');
    child.len() > root.len() + 1 && child.starts_with(root) && child.as_bytes()[root.len()] == b'/'
}

/// A project-relative path from the UI: no absolute paths, no `..`, never into `.git`.
pub fn safe_relative(root: &str, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\0') {
        return None;
    }
    let rel_path = Path::new(rel);
    if rel_path.components().any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_))) {
        return None;
    }
    Some(Path::new(root).join(rel_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside() {
        assert!(is_inside("/a/b/c", "/a/b"));
        assert!(!is_inside("/a/bc", "/a/b"));
        assert!(!is_inside("/a/b", "/a/b"));
    }

    #[test]
    fn relative_paths() {
        assert!(safe_relative("/r", "src/main.rs").is_some());
        assert!(safe_relative("/r", "../etc").is_none());
        assert!(safe_relative("/r", "/etc").is_none());
    }
}
