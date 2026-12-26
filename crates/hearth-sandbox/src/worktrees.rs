//! Git worktrees HIDE created for agents. A worktree's Git data lives in the main repository,
//! outside the folder the sandbox opens, so a sandbox there needs extra rights. They come only
//! from this list in the support folder, never from the worktree's `.git` file, which the agent
//! could point anywhere.

use hearth_core::{HearthError, HearthResult, paths};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    /// Folder of the worktree.
    pub path: String,
    /// Folder of the main repository.
    pub repo: String,
    pub branch: String,
    /// Branch it was started from.
    pub base: String,
    /// Its folder below `<repo>/.git/worktrees`.
    pub admin: String,
}

impl Worktree {
    pub fn git_dir(&self) -> String {
        format!("{}/.git", self.repo)
    }
}

static LOCK: Mutex<()> = Mutex::new(());

fn file() -> PathBuf {
    paths::support_dir().join("worktrees.json")
}

fn read(file: &Path) -> Vec<Worktree> {
    std::fs::read(file).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
}

fn update(file: &Path, f: impl FnOnce(&mut Vec<Worktree>)) -> HearthResult<()> {
    let _l = LOCK.lock();
    let mut list = read(file);
    f(&mut list);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let data = serde_json::to_vec_pretty(&list).map_err(|e| HearthError::invalid(e.to_string()))?;
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, file)?;
    Ok(())
}

/// Worktrees whose folder still exists.
pub fn all() -> Vec<Worktree> {
    read(&file()).into_iter().filter(|w| Path::new(&w.path).is_dir()).collect()
}

pub fn add(w: Worktree) -> HearthResult<()> {
    update(&file(), |l| {
        l.retain(|x| x.path != w.path);
        l.push(w);
    })
}

pub fn forget(path: &str) -> HearthResult<()> {
    update(&file(), |l| l.retain(|x| x.path != path))
}

fn containing<'a>(list: &'a [Worktree], directory: &str) -> Option<&'a Worktree> {
    list.iter().find(|w| same_folder(&w.path, directory) || paths::is_inside(directory, &w.path))
}

/// Windows: case-insensitive, either separator.
pub fn same_folder(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        let n = |s: &str| s.replace('\\', "/").trim_end_matches('/').to_lowercase();
        return n(a) == n(b);
    }
    a == b
}

/// The worktree a (resolved) folder belongs to.
pub fn of(directory: &str) -> Option<Worktree> {
    containing(&all(), directory).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_kept_and_looked_up_by_folder() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("sub/worktrees.json");
        let w = |p: &str| Worktree { path: p.into(), repo: "/r".into(), branch: "b".into(), base: "main".into(), admin: "b".into() };
        update(&f, |l| l.extend([w("/w/a"), w("/w/ab")])).unwrap();
        let l = read(&f);
        assert_eq!(containing(&l, "/w/a/module").unwrap().path, "/w/a");
        assert_eq!(containing(&l, "/w/ab").unwrap().path, "/w/ab");
        assert!(containing(&l, "/w/abc").is_none() && containing(&l, "/w").is_none());
        update(&f, |l| l.retain(|x| x.path != "/w/a")).unwrap();
        assert_eq!(read(&f).len(), 1);
    }
}
