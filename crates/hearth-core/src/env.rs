//! The environment GUI apps lack: the login shell's PATH and lookup of tools on it.

use once_cell::sync::Lazy;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// PATH of the user's login shell (GUI apps start with a minimal PATH), plus common tool folders.
pub static SEARCH_PATH: Lazy<Vec<String>> = Lazy::new(|| {
    if cfg!(windows) {
        return windows_search_path();
    }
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

/// Windows: GUI apps get the full PATH from Explorer. The user and machine PATH from the
/// registry come first (an app started before an install still finds the new tool), then the
/// process PATH and the usual per-user tool folders.
fn windows_search_path() -> Vec<String> {
    let mut dirs: Vec<String> = Vec::new();
    for key in [r"HKCU\Environment", r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment"] {
        if let Some(value) = registry_value(key, "Path") {
            dirs.extend(value.split(';').map(expand_windows_vars));
        }
    }
    if let Ok(p) = std::env::var("PATH") {
        dirs.extend(p.split(';').map(str::to_string));
    }
    let home = crate::paths::home_str();
    if let Some(appdata) = dirs::data_dir() {
        dirs.push(crate::paths::to_slash(&appdata.join("npm")));
    }
    for d in [format!("{home}/.local/bin"), format!("{home}/.cargo/bin"), format!("{home}/.bun/bin")] {
        dirs.push(d);
    }
    let mut seen = std::collections::HashSet::new();
    dirs.into_iter()
        .map(|d| d.trim().trim_matches('"').replace('\\', "/").trim_end_matches('/').to_string())
        .filter(|d| !d.is_empty() && seen.insert(d.to_lowercase()))
        .collect()
}

/// `%NAME%` in a registry PATH entry (REG_EXPAND_SZ).
fn expand_windows_vars(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                out.push_str(&std::env::var(name).unwrap_or_else(|_| format!("%{name}%")));
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// A string value from the registry via `reg.exe` (no extra crate for two lookups).
fn registry_value(key: &str, name: &str) -> Option<String> {
    let mut cmd = Command::new("reg");
    cmd.args(["query", key, "/v", name]).stdin(Stdio::null()).stderr(Stdio::null());
    no_window(&mut cmd);
    let out = cmd.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().find_map(|l| {
        let l = l.trim();
        l.strip_prefix(name)?.trim_start().split_once("REG_").and_then(|(_, r)| r.split_once(char::is_whitespace)).map(|(_, v)| v.trim().to_string())
    })
}

/// Windows: no console window flashes up for a helper process started from the GUI app.
pub fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Executable file extensions on Windows (`PATHEXT`), lower case with the dot.
fn path_ext() -> Vec<String> {
    std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
        .split(';')
        .filter(|e| !e.is_empty())
        .map(|e| e.to_lowercase())
        .collect()
}

#[cfg(unix)]
pub fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

/// Windows: a file with an executable extension (`PATHEXT`).
#[cfg(not(unix))]
pub fn is_executable(path: &Path) -> bool {
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase()));
    path.is_file() && ext.is_some_and(|e| path_ext().contains(&e))
}

/// First executable called `name` on the login shell's PATH (Windows: also `name` plus each
/// `PATHEXT` extension, `.exe` before `.cmd`).
pub fn which(name: &str) -> Option<PathBuf> {
    if cfg!(windows) {
        let exts = path_ext();
        return SEARCH_PATH.iter().find_map(|d| {
            let base = Path::new(d).join(name);
            if is_executable(&base) {
                return Some(base);
            }
            exts.iter().map(|e| Path::new(d).join(format!("{name}{e}"))).find(|p| p.is_file())
        });
    }
    SEARCH_PATH.iter().map(|d| Path::new(d).join(name)).find(|p| is_executable(p))
}

/// The PATH separator: `;` on Windows, `:` elsewhere.
pub const PATH_SEPARATOR: &str = if cfg!(windows) { ";" } else { ":" };

pub fn path_value(extra_front: &[String]) -> String {
    extra_front.iter().chain(SEARCH_PATH.iter()).cloned().collect::<Vec<_>>().join(PATH_SEPARATOR)
}

/// `bin/java` of a JDK (`bin/java.exe` on Windows).
pub fn java_binary(home: &Path) -> PathBuf {
    home.join(if cfg!(windows) { "bin/java.exe" } else { "bin/java" })
}

/// `JAVA_HOME` of the user's login shell (GUI apps don't inherit it), if it points to a JDK.
pub static LOGIN_JAVA_HOME: Lazy<Option<String>> = Lazy::new(|| {
    if cfg!(windows) {
        return std::env::var("JAVA_HOME")
            .ok()
            .or_else(|| registry_value(r"HKCU\Environment", "JAVA_HOME"))
            .or_else(|| registry_value(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment", "JAVA_HOME"))
            .map(|h| h.replace('\\', "/"))
            .filter(|h| is_jdk_home(h));
    }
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
    is_executable(&java_binary(Path::new(home)))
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
    if cfg!(windows) {
        // Installers (Temurin, Microsoft, Oracle, Zulu, Corretto) and Scoop.
        for base in ["C:/Program Files", "C:/Program Files (x86)"] {
            for vendor in ["Java", "Eclipse Adoptium", "Microsoft", "Zulu", "Amazon Corretto", "BellSoft", "SapMachine/JDK"] {
                scan(format!("{base}/{vendor}"), "");
            }
        }
        scan(format!("{home}/.jdks"), "");
        scan(format!("{home}/scoop/apps"), "current");
    }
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
        .filter(|(_, p)| is_executable(&java_binary(p)))
        .filter_map(|(name, p)| {
            let real = std::fs::canonicalize(&p).unwrap_or(p.clone());
            seen.insert(real).then(|| Jdk { version: jdk_version(&p), home: crate::paths::to_slash(&p), name })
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
