//! Getting files: shallow Git checkouts (HTTPS only, no hooks, no prompts) and bounded copies.
//! Runs on the host, not in the sandbox: it only writes below Hearth's support folder, and
//! nothing fetched runs here — plugin code only ever runs inside an agent's sandbox.

use hearth_core::{HearthError, HearthResult};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MAX_FILES: usize = 4000;
pub const MAX_BYTES: u64 = 128 << 20;

/// `owner/repo`, an HTTPS Git URL or an absolute local folder → what to fetch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Git(String),
    Local(PathBuf),
}

pub fn valid_git_url(url: &str) -> bool {
    url.starts_with("https://")
        && url.len() < 512
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
        && url["https://".len()..].split('/').next().is_some_and(|h| !h.is_empty() && !h.starts_with('-'))
}

fn valid_ref(r: &str) -> bool {
    !r.is_empty() && r.len() < 256 && !r.starts_with('-') && !r.contains("..") && r.chars().all(|c| c.is_ascii_alphanumeric() || "._/-+".contains(c))
}

pub fn locate(source: &str) -> HearthResult<Location> {
    let s = source.trim();
    let home = hearth_core::paths::home_str();
    if let Some(rest) = s.strip_prefix("~/") {
        return locate(&format!("{home}/{rest}"));
    }
    // An absolute folder (Windows: `C:\…` or `C:/…`).
    if s.starts_with('/') || (cfg!(windows) && std::path::Path::new(s).is_absolute()) {
        let p = PathBuf::from(hearth_core::paths::resolve(s));
        return if p.is_dir() { Ok(Location::Local(p)) } else { Err(HearthError::not_found(s)) };
    }
    if valid_git_url(s) {
        return Ok(Location::Git(s.to_owned()));
    }
    let parts: Vec<&str> = s.split('/').collect();
    let part_ok = |p: &str| !p.is_empty() && !p.starts_with(['-', '.']) && p.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    if parts.len() == 2 && parts.iter().all(|p| part_ok(p)) {
        return Ok(Location::Git(format!("https://github.com/{s}.git")));
    }
    Err(HearthError::invalid("Use owner/repo, an https:// Git URL or a local folder."))
}

fn git(args: &[&str], cwd: &Path) -> HearthResult<String> {
    let out = Command::new(hearth_core::env::which("git").unwrap_or_else(|| "git".into()))
        .args(["-c", "core.hooksPath=/dev/null", "-c", "protocol.allow=never", "-c", "protocol.https.allow=always", "-c", "advice.detachedHead=false"])
        .args(args)
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_LFS_SKIP_SMUDGE", "1")
        .env("PATH", hearth_core::env::path_value(&[]))
        .output()
        .map_err(|e| HearthError::Git(format!("git: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let line = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("failed");
        return Err(HearthError::Git(format!("git {}: {}", args.first().unwrap_or(&""), line.trim())));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Checks out `url` (at `sha`, else `reference`, else its default branch) into the new
/// folder `dest`, only `subdir` when given. Returns the commit.
pub fn checkout(url: &str, reference: Option<&str>, sha: Option<&str>, subdir: Option<&str>, dest: &Path) -> HearthResult<String> {
    if !valid_git_url(url) {
        return Err(HearthError::invalid(format!("Only https:// Git sources are supported: {url}")));
    }
    for r in reference.iter().chain(sha.iter()) {
        if !valid_ref(r) {
            return Err(HearthError::invalid(format!("Invalid Git reference: {r}")));
        }
    }
    std::fs::create_dir_all(dest)?;
    git(&["init", "-q"], dest)?;
    git(&["remote", "add", "origin", url], dest)?;
    let mut fetch = vec!["fetch", "-q", "--depth", "1", "--no-tags"];
    if subdir.is_some() {
        fetch.push("--filter=blob:none");
    }
    fetch.push("origin");
    let want = sha.or(reference).unwrap_or("HEAD");
    let mut f = fetch.clone();
    f.push(want);
    if let Err(e) = git(&f, dest) {
        // Servers that don't serve commits by id: take the branch, then check the pin.
        if sha.is_none() {
            return Err(e);
        }
        let mut f = fetch.clone();
        f.push(reference.unwrap_or("HEAD"));
        git(&f, dest)?;
    }
    if let Some(sub) = subdir {
        let sub = sub.trim_matches('/').trim_start_matches("./");
        if sub.is_empty() || sub.split('/').any(|p| p == ".." || p.is_empty()) {
            return Err(HearthError::invalid(format!("Invalid plugin path: {sub}")));
        }
        git(&["sparse-checkout", "set", "--no-cone", &format!("/{sub}/")], dest)?;
    }
    git(&["checkout", "-q", "--detach", "FETCH_HEAD"], dest)?;
    let commit = git(&["rev-parse", "HEAD"], dest)?;
    if let Some(pin) = sha {
        if !commit.starts_with(pin) {
            return Err(HearthError::Git(format!("The pinned commit {pin} is not available (got {commit}).")));
        }
    }
    Ok(commit)
}

/// `rel` below `root`, refusing anything that leaves it.
pub fn below(root: &Path, rel: &str) -> HearthResult<PathBuf> {
    let rel = rel.trim().trim_start_matches("./").trim_end_matches('/');
    if rel.is_empty() {
        return Ok(root.to_path_buf());
    }
    let p = Path::new(rel);
    if p.is_absolute() || p.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Err(HearthError::invalid(format!("Invalid plugin path: {rel}")));
    }
    Ok(root.join(p))
}

/// Copies `from` into the new folder `to`: no `.git`, symlinks only when they resolve inside
/// `from` (copied as files), bounded in files and bytes.
pub fn copy_tree(from: &Path, to: &Path) -> HearthResult<(usize, u64)> {
    let base = std::fs::canonicalize(from).map_err(|_| HearthError::not_found(from.display().to_string()))?;
    let (mut files, mut bytes) = (0usize, 0u64);
    let mut stack = vec![base.clone()];
    while let Some(dir) = stack.pop() {
        let rel = dir.strip_prefix(&base).unwrap_or(Path::new(""));
        std::fs::create_dir_all(to.join(rel))?;
        for e in std::fs::read_dir(&dir)?.flatten() {
            let name = e.file_name();
            if name == ".git" {
                continue;
            }
            let path = e.path();
            let Ok(real) = std::fs::canonicalize(&path) else { continue };
            if !real.starts_with(&base) {
                continue;
            }
            let meta = std::fs::metadata(&real)?;
            if meta.is_dir() {
                if e.file_type().is_ok_and(|t| t.is_symlink()) {
                    continue; // a link to a folder inside: its files are copied once already
                }
                stack.push(path);
            } else if meta.is_file() {
                files += 1;
                bytes += meta.len();
                if files > MAX_FILES || bytes > MAX_BYTES {
                    return Err(HearthError::invalid(format!(
                        "The plugin is too large (more than {MAX_FILES} files or {} MiB).",
                        MAX_BYTES >> 20
                    )));
                }
                std::fs::copy(&real, to.join(rel).join(&name))?;
            }
        }
    }
    Ok((files, bytes))
}

/// Content fingerprint of a folder (paths and bytes; `.git` ignored).
pub fn digest(root: &Path) -> String {
    // Sees what `copy_tree` copies: symlinks resolving inside count as their files.
    let base = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut entries = vec![];
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            if e.file_name() == ".git" {
                continue;
            }
            let p = e.path();
            let link = e.file_type().is_ok_and(|t| t.is_symlink());
            if !std::fs::canonicalize(&p).is_ok_and(|r| r.starts_with(&base)) {
                continue;
            }
            match std::fs::metadata(&p) {
                Ok(m) if m.is_dir() && !link => stack.push(p),
                Ok(m) if m.is_file() => entries.push(p),
                _ => {}
            }
        }
    }
    entries.sort();
    let mut h = Sha256::new();
    for p in entries.iter().take(MAX_FILES) {
        h.update(p.strip_prefix(root).unwrap_or(p).to_string_lossy().as_bytes());
        h.update([0]);
        if let Ok(data) = std::fs::read(p) {
            h.update(Sha256::digest(&data));
        }
    }
    hex::encode(h.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations() {
        assert_eq!(locate("anthropics/claude-plugins-official").unwrap(), Location::Git("https://github.com/anthropics/claude-plugins-official.git".into()));
        assert_eq!(locate("https://gitlab.com/a/b.git").unwrap(), Location::Git("https://gitlab.com/a/b.git".into()));
        assert!(locate("http://x/y").is_err());
        assert!(locate("-o/x").is_err());
        assert!(locate("a/b/c").is_err());
        assert!(locate("ext::sh -c x").is_err());
    }

    #[test]
    #[cfg(unix)]
    fn copies_inside_only() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("src");
        std::fs::create_dir_all(src.join("a/.git")).unwrap();
        std::fs::write(src.join("a/x.md"), "x").unwrap();
        std::fs::write(src.join("a/.git/config"), "x").unwrap();
        std::fs::write(t.path().join("secret"), "s").unwrap();
        std::os::unix::fs::symlink(t.path().join("secret"), src.join("leak")).unwrap();
        std::os::unix::fs::symlink(src.join("a/x.md"), src.join("ok.md")).unwrap();
        let dst = t.path().join("dst");
        let (files, _) = copy_tree(&src, &dst).unwrap();
        assert_eq!(files, 2);
        assert!(dst.join("a/x.md").is_file() && dst.join("ok.md").is_file());
        assert!(!dst.join("leak").exists() && !dst.join("a/.git").exists());
        assert_eq!(digest(&src), digest(&dst));
    }

    #[test]
    fn below_refuses_escapes() {
        let r = Path::new("/m");
        assert_eq!(below(r, "./plugins/a").unwrap(), PathBuf::from("/m/plugins/a"));
        assert!(below(r, "../x").is_err());
        assert!(below(r, "/etc").is_err());
    }
}
