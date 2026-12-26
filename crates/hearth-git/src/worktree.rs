//! Worktrees for agents: each session can work in a folder and on a branch of its own.

use crate::host::{self, mutate, read};
use hearth_sandbox::worktrees::{self, Worktree};
use std::path::Path;

/// `<parent>/<project>.worktrees/<branch>`, next to the project.
fn folder(repo: &str, branch: &str) -> Option<String> {
    let p = Path::new(repo);
    let name = p.file_name()?.to_string_lossy().into_owned();
    Some(hearth_core::paths::to_slash(&p.parent()?.join(format!("{name}.worktrees")).join(branch.replace('/', "-"))))
}

/// `path` relative to the folder `top` it lies in (Windows: case-insensitive).
fn strip_folder<'a>(path: &'a str, top: &str) -> Option<&'a str> {
    if !hearth_core::paths::is_inside(path, top) {
        return None;
    }
    Some(&path[top.trim_end_matches('/').len() + 1..])
}

/// The main repository of a project folder (also from inside one of its worktrees).
fn main_repo(dir: &str) -> Result<String, String> {
    if let Some(w) = worktrees::of(dir) {
        return Ok(w.repo);
    }
    let top = host::toplevel(dir).ok_or("Not a Git repository.")?;
    // Elsewhere (submodule, foreign worktree) `.git` is a file whose target can't be trusted.
    let git = Path::new(&top).join(".git");
    if !std::fs::symlink_metadata(&git).is_ok_and(|m| m.is_dir()) {
        return Err("Worktrees need a regular repository with its own .git folder.".into());
    }
    Ok(top)
}

/// Creates a branch and a worktree for it, starting at the current commit of `dir`.
/// Returns the folder to open (the same subfolder the project has in its repository).
pub fn create(dir: &str, branch: &str) -> Result<String, String> {
    if !crate::ops::valid_ref(branch) {
        return Err("Invalid branch name.".into());
    }
    let repo = main_repo(dir)?;
    let head = read(&["rev-parse", "--verify", "-q", "HEAD"], dir).ok_or("The repository has no commit yet.")?;
    let base = host::snapshot(dir).branch;
    let path = folder(&repo, branch).ok_or("Invalid project folder.")?;
    if Path::new(&path).exists() {
        return Err(format!("The folder already exists: {path}"));
    }
    if let Some(parent) = Path::new(&path).parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let r = mutate(&["worktree", "add", "-q", "-b", branch, "--", &path, head.trim()], &repo);
    if !r.ok {
        return Err(r.output);
    }
    let path = hearth_core::paths::resolve(&path);
    // Fresh from Git, so its `.git` file can still be trusted.
    let own = read(&["rev-parse", "--absolute-git-dir"], &path).map(|s| hearth_core::paths::resolve(s.trim()));
    let list = hearth_core::paths::resolve(&format!("{repo}/.git/worktrees"));
    let admin = own.as_deref().and_then(|o| o.strip_prefix(&format!("{list}/"))).filter(|a| !a.contains('/')).map(String::from);
    let Some(admin) = admin else {
        mutate(&["worktree", "remove", "--force", "--", &path], &repo);
        return Err("The worktree could not be set up.".into());
    };
    let w = Worktree { path: path.clone(), repo: repo.clone(), branch: branch.into(), base, admin };
    worktrees::add(w).map_err(|e| e.to_string())?;
    let slashed = dir.replace('\\', "/");
    let sub = host::toplevel(dir).and_then(|t| strip_folder(&slashed, &t).map(String::from));
    Ok(match sub.map(|s| Path::new(&path).join(s)).filter(|p| p.is_dir()) {
        Some(p) => hearth_core::paths::to_slash(&p),
        None => path,
    })
}

/// HIDE's worktrees of the repository `dir` belongs to.
pub fn list(dir: &str) -> Vec<Worktree> {
    let Ok(repo) = main_repo(dir) else { return vec![] };
    worktrees::all().into_iter().filter(|w| worktrees::same_folder(&w.repo, &repo)).collect()
}

/// Removes a worktree HIDE created; its branch stays. Without `force` Git refuses when there
/// are uncommitted changes.
pub fn remove(path: &str, force: bool) -> Result<(), String> {
    let w = worktrees::all().into_iter().find(|w| worktrees::same_folder(&w.path, path)).ok_or("Not a worktree of HIDE.")?;
    let mut a = vec!["worktree", "remove"];
    if force {
        a.push("--force");
    }
    a.extend(["--", path]);
    let r = mutate(&a, &w.repo);
    if !r.ok {
        return Err(r.output);
    }
    worktrees::forget(&w.path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_sit_next_to_the_project() {
        assert_eq!(folder("/Users/u/shop", "agent/fix-x").as_deref(), Some("/Users/u/shop.worktrees/agent-fix-x"));
    }

    #[test]
    fn create_work_and_remove() {
        let t = tempfile::tempdir().unwrap();
        let top = t.path().canonicalize().unwrap();
        // SAFETY: the only test in this crate that reads the support folder.
        unsafe { std::env::set_var("HEARTH_SUPPORT_DIR", top.join("support")) };
        let repo = top.join("shop");
        std::fs::create_dir_all(repo.join("app")).unwrap();
        let dir = hearth_core::paths::to_slash(&repo);
        let git = |d: &str, a: &[&str]| {
            let mut c = std::process::Command::new(if cfg!(windows) { "git" } else { "/usr/bin/git" });
            assert!(c.arg("-C").arg(d).args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(a).status().unwrap().success());
        };
        git(&dir, &["init", "-q", "-b", "main"]);
        assert!(create(&dir, "x").is_err(), "no commit yet");
        std::fs::write(repo.join("app/a"), "a").unwrap();
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "a"]);
        assert!(create(&dir, "--force").is_err());

        let sub = create(&format!("{dir}/app"), "agent/one").unwrap();
        assert!(sub.ends_with("shop.worktrees/agent-one/app"));
        let w = worktrees::of(&sub).unwrap();
        assert_eq!((w.repo.as_str(), w.base.as_str(), w.branch.as_str()), (dir.as_str(), "main", "agent/one"));
        assert!(Path::new(&w.git_dir()).join("worktrees").join(&w.admin).is_dir());
        assert_eq!(host::snapshot(&w.path).branch, "agent/one");
        // From inside a worktree the next one still belongs to the main repository.
        create(&w.path, "agent/two").unwrap();
        assert_eq!(list(&dir).len(), 2);

        std::fs::write(format!("{}/new", w.path), "x").unwrap();
        assert!(remove(&w.path, false).is_err(), "uncommitted work is not thrown away");
        assert!(Path::new(&w.path).exists());
        remove(&w.path, true).unwrap();
        assert!(!Path::new(&w.path).exists());
        assert!(host::branches(&dir).iter().any(|b| b.name == "agent/one"), "the branch stays");
        assert!(remove(&dir, true).is_err(), "never the project itself");
        assert_eq!(list(&dir).len(), 1);
    }
}
