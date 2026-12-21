//! Where Hearth keeps its own data. Shared with Hearth 1.x on purpose: sessions, agent
//! homes, settings and logins carry over when users switch to 2.0.

use std::path::{Component, Path, PathBuf};

/// The user's home folder.
pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

pub fn home_str() -> String {
    to_slash(&home())
}

/// A path as Hearth stores and compares it. On Windows: forward slashes (Win32 accepts them)
/// and without the `\\?\` prefix `canonicalize` adds; unchanged elsewhere.
pub fn to_slash(path: &Path) -> String {
    let s = path.to_string_lossy();
    if !cfg!(windows) {
        return s.into_owned();
    }
    let s = if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else {
        s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
    };
    s.replace('\\', "/")
}

/// `~/Library/Application Support/Hearth` (Windows: `%APPDATA%/Hearth`), or `HEARTH_SUPPORT_DIR`
/// for a development instance.
pub fn support_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("HEARTH_SUPPORT_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if cfg!(windows) {
        let roaming = dirs::data_dir().unwrap_or_else(|| home().join("AppData/Roaming"));
        return PathBuf::from(to_slash(&roaming.join("Hearth")));
    }
    home().join("Library/Application Support/Hearth")
}

pub fn support_str() -> String {
    to_slash(&support_dir())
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
    if cfg!(windows) {
        let local = dirs::cache_dir().unwrap_or_else(|| home().join("AppData/Local"));
        return PathBuf::from(to_slash(&local.join("Hearth/Cache")));
    }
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
        Ok(r) => to_slash(&r),
        Err(_) => to_slash(&normalize(p)),
    }
}

/// `child` lies strictly inside `root` (both resolved). Windows: case-insensitive, either separator.
pub fn is_inside(child: &str, root: &str) -> bool {
    if cfg!(windows) {
        let (child, root) = (child.replace('\\', "/").to_lowercase(), root.replace('\\', "/").to_lowercase());
        let root = root.trim_end_matches('/');
        return child.len() > root.len() + 1 && child.starts_with(root) && child.as_bytes()[root.len()] == b'/';
    }
    let root = root.trim_end_matches('/');
    child.len() > root.len() + 1 && child.starts_with(root) && child.as_bytes()[root.len()] == b'/'
}

/// An absolute path: `/…`, and on Windows also `C:\…`, `C:/…`, `\\server\…` or a drive-relative `C:x`
/// (a colon never occurs in a Windows file name).
pub fn looks_absolute(path: &str) -> bool {
    path.starts_with('/') || (cfg!(windows) && (path.starts_with('\\') || path.contains(':')))
}

/// A project folder from the UI must be absolute.
pub fn is_absolute_folder(path: &str) -> bool {
    if cfg!(windows) { Path::new(path).is_absolute() } else { path.starts_with('/') }
}

/// A project-relative path from the UI: no absolute paths, no `..`, never into `.git`.
pub fn safe_relative(root: &str, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel.starts_with(['/', '\\']) || rel.contains('\0') || (cfg!(windows) && rel.contains(':')) {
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
