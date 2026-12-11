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

/// `JAVA_HOME` of the user's login shell (GUI apps don't inherit it), if it points to a JDK.
pub static LOGIN_JAVA_HOME: Lazy<Option<String>> = Lazy::new(|| {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let out = Command::new(&shell)
        .args(["-l", "-c", "printf %s \"$JAVA_HOME\""])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let value = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!value.is_empty() && is_jdk_home(&value)).then_some(value).or_else(|| std::env::var("JAVA_HOME").ok().filter(|h| is_jdk_home(h)))
});

pub fn is_jdk_home(home: &str) -> bool {
    is_executable(&Path::new(home).join("bin/java"))
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Jdk {
    /// Value for `JAVA_HOME`.
    pub home: String,
    /// `JAVA_VERSION` from the JDK's `release` file, e.g. "21.0.5".
    pub version: String,
    /// Folder name, e.g. "temurin-21.jdk".
    pub name: String,
}

/// JDKs in the usual places: macOS JavaVirtualMachines, Homebrew, SDKMAN and the login shell's `JAVA_HOME`.
pub fn installed_jdks() -> Vec<Jdk> {
    let home = crate::paths::home_str();
    let mut homes: Vec<(String, PathBuf)> = vec![];
    let mut scan = |dir: String, sub: &str| {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name == "current" || name.starts_with('.') {
                    continue;
                }
                let p = if sub.is_empty() { e.path() } else { e.path().join(sub) };
                homes.push((name, p));
            }
        }
    };
    scan(format!("{home}/Library/Java/JavaVirtualMachines"), "Contents/Home");
    scan("/Library/Java/JavaVirtualMachines".into(), "Contents/Home");
    scan(format!("{home}/.sdkman/candidates/java"), "");
    for prefix in ["/opt/homebrew/opt", "/usr/local/opt"] {
        if let Ok(rd) = std::fs::read_dir(prefix) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with("openjdk") {
                    homes.push((name, e.path().join("libexec/openjdk.jdk/Contents/Home")));
                }
            }
        }
    }
    if let Some(h) = LOGIN_JAVA_HOME.as_ref() {
        homes.push((Path::new(h).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), PathBuf::from(h)));
    }
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<Jdk> = homes
        .into_iter()
        .filter(|(_, p)| is_executable(&p.join("bin/java")))
        .filter_map(|(name, p)| {
            let real = std::fs::canonicalize(&p).unwrap_or(p.clone());
            seen.insert(real).then(|| Jdk { version: jdk_version(&p), home: p.to_string_lossy().into_owned(), name })
        })
        .collect();
    out.sort_by(|a, b| major(&b.version).cmp(&major(&a.version)).then(a.name.cmp(&b.name)));
    out
}

fn jdk_version(home: &Path) -> String {
    std::fs::read_to_string(home.join("release"))
        .ok()
        .and_then(|r| r.lines().find_map(|l| l.strip_prefix("JAVA_VERSION=").map(|v| v.trim().trim_matches('"').to_string())))
        .unwrap_or_default()
}

fn major(version: &str) -> u32 {
    let v = version.strip_prefix("1.").unwrap_or(version);
    v.split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

#[cfg(test)]
mod jdk_tests {
    use super::*;

    #[test]
    fn majors() {
        assert_eq!(major("1.8.0_292"), 8);
        assert_eq!(major("21.0.5"), 21);
        assert_eq!(major(""), 0);
    }
}
