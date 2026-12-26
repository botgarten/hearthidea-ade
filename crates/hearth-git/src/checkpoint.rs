//! Checkpoints: the project's files before each turn of an agent, to go back to.
//!
//! They live in a repository of their own in Hearth's support folder: the user's repository,
//! index and history are never touched, projects without Git work too, and a sandboxed agent
//! can't reach them. Ignored files are not part of a checkpoint and are never changed.

use crate::host::{host_command, options};
use parking_lot::Mutex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{SystemTime, UNIX_EPOCH};

/// Newest checkpoints kept per project.
const KEEP: usize = 100;

/// One writer at a time: Git locks the index, and pruning must not meet a half-written tree.
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    pub id: String,
    /// Milliseconds since 1970.
    pub at: u64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    /// Checkpoint of the state before going back.
    pub undo: String,
    pub restored: usize,
    pub deleted: usize,
}

struct Store {
    git_dir: PathBuf,
    root: String,
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn split(out: &str) -> impl Iterator<Item = &str> {
    out.split('\0').filter(|s| !s.is_empty())
}

impl Store {
    fn at(base: &Path, root: &str) -> Store {
        // Windows: forward slashes and no `\\?\` prefix, which Git can't read.
        let root = hearth_core::paths::to_slash(Path::new(root));
        let hash = hex::encode(Sha256::digest(root.as_bytes()));
        Store { git_dir: PathBuf::from(hearth_core::paths::to_slash(&base.join(&hash[..32]))), root }
    }

    fn open(base: &Path, root: &str) -> Result<Store, String> {
        let s = Store::at(base, root);
        if !s.git_dir.join("HEAD").exists() {
            std::fs::create_dir_all(&s.git_dir).map_err(|e| e.to_string())?;
            s.git(&["init", "-q", "--template="], None)?;
            let info = s.git_dir.join("info");
            std::fs::create_dir_all(&info).map_err(|e| e.to_string())?;
            // Files are kept byte for byte, whatever the project's .gitattributes say.
            std::fs::write(info.join("attributes"), "* -text -eol -ident -filter -working-tree-encoding\n").map_err(|e| e.to_string())?;
        }
        let own = std::fs::read_to_string(Path::new(root).join(".git/info/exclude")).unwrap_or_default();
        std::fs::write(s.git_dir.join("info/exclude"), format!("node_modules/\n.DS_Store\n{own}\n")).map_err(|e| e.to_string())?;
        Ok(s)
    }

    fn output(&self, args: &[&str], input: Option<&[u8]>) -> Result<std::process::Output, String> {
        let mut all = options();
        all.extend(["-c", "core.bare=false", "-c", "core.compression=1", "-c", "gc.auto=0", "-c", "core.quotePath=false"].map(String::from));
        all.extend(["-C".into(), self.root.clone()]);
        all.extend([format!("--git-dir={}", self.git_dir.display()), format!("--work-tree={}", self.root)]);
        all.extend(args.iter().map(|s| s.to_string()));
        let mut c = host_command(&all);
        for who in ["AUTHOR", "COMMITTER"] {
            c.env(format!("GIT_{who}_NAME"), "HIDE").env(format!("GIT_{who}_EMAIL"), "checkpoint@localhost");
        }
        c.stdout(Stdio::piped()).stderr(Stdio::piped());
        let Some(data) = input else { return c.output().map_err(|e| e.to_string()) };
        let mut child = c.stdin(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
        let mut stdin = child.stdin.take().ok_or("No input.")?;
        let data = data.to_vec();
        // Written on the side: Git may answer before it has read everything.
        let writer = std::thread::spawn(move || {
            let _ = stdin.write_all(&data);
        });
        let out = child.wait_with_output().map_err(|e| e.to_string());
        let _ = writer.join();
        out
    }

    fn git(&self, args: &[&str], input: Option<&[u8]>) -> Result<String, String> {
        let out = self.output(args, input)?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// The project's files as a tree. Fails rather than leaving out a file it can't read:
    /// going back would take a missing file for a new one.
    fn tree(&self) -> Result<String, String> {
        for _ in 0..50 {
            let Err(e) = self.git(&["add", "-A", "."], None) else { break };
            // A nested repository without a commit: Git can't even note its version. Left alone
            // like any other nested repository.
            let nested = e.lines().find_map(|l| l.strip_prefix("error: '")?.strip_suffix("/' does not have a commit checked out"));
            let Some(dir) = nested else { return Err(e) };
            let escaped: String = dir.chars().flat_map(|c| if "\\*?[ ".contains(c) { vec!['\\', c] } else { vec![c] }).collect();
            let mut f = std::fs::OpenOptions::new().append(true).open(self.git_dir.join("info/exclude")).map_err(|e| e.to_string())?;
            writeln!(f, "/{escaped}/").map_err(|e| e.to_string())?;
        }
        Ok(self.git(&["write-tree"], None)?.trim().to_string())
    }

    fn save(&self, title: &str) -> Result<Checkpoint, String> {
        let tree = self.tree()?;
        if let Some(last) = self.list()?.into_iter().next() {
            if self.git(&["rev-parse", &format!("{}^{{tree}}", last.id)], None)?.trim() == tree {
                return Ok(last);
            }
        }
        let title: String = title.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(120).collect();
        let title = if title.trim().is_empty() { "Checkpoint".to_string() } else { title };
        let id = self.git(&["commit-tree", &tree, "-m", &title], None)?.trim().to_string();
        let mut at = now_ms();
        while self.git_dir.join(format!("refs/checkpoints/{at}")).exists() {
            at += 1;
        }
        self.git(&["update-ref", &format!("refs/checkpoints/{at}"), &id], None)?;
        Ok(Checkpoint { id, at, title })
    }

    /// Newest first.
    fn list(&self) -> Result<Vec<Checkpoint>, String> {
        let out = self.git(&["for-each-ref", "--sort=-refname", "--format=%(objectname)%09%(refname:lstrip=2)%09%(contents:subject)", "refs/checkpoints"], None)?;
        Ok(out
            .lines()
            .filter_map(|l| {
                let mut f = l.splitn(3, '\t');
                Some(Checkpoint { id: f.next()?.into(), at: f.next()?.parse().ok()?, title: f.next()?.into() })
            })
            .collect())
    }

    fn prune(&self) -> Result<(), String> {
        let list = self.list()?;
        // In steps, so that not every turn cleans up.
        if list.len() < KEEP + 20 {
            return Ok(());
        }
        for c in &list[KEEP..] {
            self.git(&["update-ref", "-d", &format!("refs/checkpoints/{}", c.at)], None)?;
        }
        self.git(&["prune", "--expire=now"], None).map(|_| ())
    }

    /// Changed paths between two trees (without nested repositories): (status, path).
    fn changes(&self, from: &str, to: &str) -> Result<Vec<(char, String)>, String> {
        let out = self.git(&["diff-tree", "-r", "-z", "--no-renames", from, to], None)?;
        let mut parts = split(&out);
        let mut v = vec![];
        while let (Some(meta), Some(path)) = (parts.next(), parts.next()) {
            let status = meta.chars().last().and_then(|_| meta.rsplit(' ').next()?.chars().next()).unwrap_or('M');
            if !meta.contains("160000") {
                v.push((status, path.to_string()));
            }
        }
        Ok(v)
    }

    fn restore(&self, id: &str) -> Result<Restored, String> {
        let undo = self.save("Before going back")?;
        let changes = self.changes(&undo.id, id)?;
        let back: Vec<&str> = changes.iter().filter(|(s, _)| *s != 'D').map(|(_, p)| p.as_str()).collect();
        if !back.is_empty() {
            self.git(
                &["--literal-pathspecs", "restore", &format!("--source={id}"), "--worktree", "--pathspec-from-file=-", "--pathspec-file-nul"],
                Some(back.join("\0").as_bytes()),
            )?;
        }
        // Files the checkpoint doesn't know. The ones its own ignore rules cover (the rules are
        // back in place now) were there all along, unseen: they stay.
        let mut gone: Vec<&str> = changes.iter().filter(|(s, _)| *s == 'D').map(|(_, p)| p.as_str()).collect();
        gone.sort_by_key(|p| !p.ends_with(".gitignore"));
        let (rules, files): (Vec<&str>, Vec<&str>) = gone.into_iter().partition(|p| *p == ".gitignore" || p.ends_with("/.gitignore"));
        // On case-insensitive disks a renamed "a" → "A" is one file.
        let kept: HashSet<String> = back.iter().map(|p| p.to_lowercase()).collect();
        let mut deleted = 0;
        for p in rules {
            deleted += self.delete(p, &kept) as usize;
        }
        if !files.is_empty() {
            // "./": a name like ":x" would otherwise be read as pathspec magic.
            let asked: Vec<String> = files.iter().map(|p| format!("./{p}")).collect();
            let out = self.output(&["check-ignore", "--no-index", "-z", "--stdin"], Some(asked.join("\0").as_bytes()))?;
            // 1: nothing is ignored.
            if !matches!(out.status.code(), Some(0 | 1)) {
                return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
            }
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            let ignored: HashSet<&str> = split(&text).map(|p| p.strip_prefix("./").unwrap_or(p)).collect();
            for p in files.into_iter().filter(|p| !ignored.contains(p)) {
                deleted += self.delete(p, &kept) as usize;
            }
        }
        Ok(Restored { undo: undo.id, restored: back.len(), deleted })
    }

    /// Deletes a file of the project (its content is in the undo checkpoint) and folders left empty.
    fn delete(&self, rel: &str, kept: &HashSet<String>) -> bool {
        if kept.contains(&rel.to_lowercase()) {
            return false;
        }
        let Some(path) = hearth_core::paths::safe_relative(&self.root, rel) else { return false };
        let Some(parent) = path.parent() else { return false };
        // Never through a link out of the project.
        let real = std::fs::canonicalize(parent).ok();
        let top = std::fs::canonicalize(&self.root).ok();
        if real.is_none() || top.is_none() || !real.as_ref().unwrap().starts_with(top.as_ref().unwrap()) {
            return false;
        }
        if std::fs::remove_file(&path).is_err() {
            return false;
        }
        let mut dir = parent.to_path_buf();
        while dir != Path::new(&self.root) && dir.starts_with(&self.root) && std::fs::remove_dir(&dir).is_ok() {
            if !dir.pop() {
                break;
            }
        }
        true
    }
}

fn base() -> PathBuf {
    hearth_core::paths::support_dir().join("checkpoints")
}

/// Saves the project's files. Returns the newest checkpoint when nothing changed since.
pub fn create(root: &str, title: &str) -> Result<Checkpoint, String> {
    // Not a project: a snapshot of the whole home folder would take ages.
    if Path::new(root) == hearth_core::paths::home() {
        return Err("No checkpoints for the home folder.".into());
    }
    let _l = LOCK.lock();
    let s = Store::open(&base(), root)?;
    let c = s.save(title)?;
    let _ = s.prune();
    Ok(c)
}

pub fn list(root: &str) -> Result<Vec<Checkpoint>, String> {
    let _l = LOCK.lock();
    let s = Store::at(&base(), root);
    if s.git_dir.join("HEAD").exists() { s.list() } else { Ok(vec![]) }
}

/// What changed since the checkpoint, as a unified diff.
pub fn diff(root: &str, id: &str) -> Result<String, String> {
    if !valid_id(id) {
        return Err("Invalid checkpoint.".into());
    }
    let _l = LOCK.lock();
    let s = Store::open(&base(), root)?;
    let tree = s.tree()?;
    s.git(&["diff", "--no-ext-diff", "--no-textconv", "--no-renames", id, &tree], None)
}

/// Puts the project's files back to the checkpoint. The state before is saved first.
pub fn restore(root: &str, id: &str) -> Result<Restored, String> {
    if !valid_id(id) {
        return Err("Invalid checkpoint.".into());
    }
    let _l = LOCK.lock();
    Store::open(&base(), root)?.restore(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (tempfile::TempDir, Store, impl Fn(&str, &str), impl Fn(&str) -> Option<String>) {
        let t = tempfile::tempdir().unwrap();
        let top = t.path().canonicalize().unwrap();
        let root = top.join("p");
        std::fs::create_dir_all(&root).unwrap();
        let s = Store::open(&top.join("store"), &root.to_string_lossy()).unwrap();
        let (a, b) = (root.clone(), root);
        let write = move |p: &str, text: &str| {
            let f = a.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        };
        let read = move |p: &str| std::fs::read(b.join(p)).ok().map(|v| String::from_utf8(v).unwrap());
        (t, s, write, read)
    }

    #[test]
    fn goes_back_and_forward_again() {
        let (_t, s, write, read) = project();
        write("a.txt", "one\r\n");
        write("dir/ü ber.txt", "keep");
        write(".gitattributes", "*.txt text eol=lf\n");
        let c = s.save("First\nsecond line").unwrap();
        assert_eq!(c.title, "First");
        assert_eq!(s.save("same").unwrap(), c, "nothing changed");
        write("a.txt", "two");
        write("new/deep/b.txt", "b");
        std::fs::remove_file(Path::new(&s.root).join("dir/ü ber.txt")).unwrap();
        let r = s.restore(&c.id).unwrap();
        assert_eq!((r.restored, r.deleted), (2, 1));
        assert_eq!(read("a.txt").as_deref(), Some("one\r\n"), "byte for byte");
        assert_eq!(read("dir/ü ber.txt").as_deref(), Some("keep"));
        assert!(!Path::new(&s.root).join("new").exists(), "empty folders go too");
        s.restore(&r.undo).unwrap();
        assert_eq!(read("a.txt").as_deref(), Some("two"));
        assert_eq!(read("new/deep/b.txt").as_deref(), Some("b"));
        assert!(read("dir/ü ber.txt").is_none());
    }

    #[test]
    fn ignored_files_survive_changed_rules() {
        let (_t, s, write, read) = project();
        write(".gitignore", ".env\n");
        write(".env", "SECRET");
        write("a", "a");
        let c = s.save("x").unwrap();
        // The agent drops the rule: .env now looks like a new file.
        write(".gitignore", "");
        write("b", "b");
        s.restore(&c.id).unwrap();
        assert_eq!(read(".env").as_deref(), Some("SECRET"));
        assert!(read("b").is_none());
        assert_eq!(read(".gitignore").as_deref(), Some(".env\n"));
    }

    #[test]
    fn files_and_folders_swap_places() {
        let (_t, s, write, read) = project();
        write("x", "file");
        write("y/z", "nested");
        let c = s.save("x").unwrap();
        let root = Path::new(&s.root);
        std::fs::remove_file(root.join("x")).unwrap();
        std::fs::remove_dir_all(root.join("y")).unwrap();
        write("x/inner", "1");
        write("y", "2");
        s.restore(&c.id).unwrap();
        assert_eq!(read("x").as_deref(), Some("file"));
        assert_eq!(read("y/z").as_deref(), Some("nested"));
    }

    #[test]
    fn the_projects_repository_stays_untouched() {
        let (_t, s, write, _) = project();
        let git = |a: &[&str]| std::process::Command::new(if cfg!(windows) { "git" } else { "/usr/bin/git" }).arg("-C").arg(&s.root).args(a).output().unwrap().stdout;
        git(&["init", "-q"]);
        write("a", "a");
        write("staged", "s");
        git(&["add", "staged"]);
        let before = (git(&["status", "--porcelain"]), std::fs::read(Path::new(&s.root).join(".git/index")).unwrap());
        let c = s.save("x").unwrap();
        write("a", "b");
        s.restore(&c.id).unwrap();
        assert_eq!(before, (git(&["status", "--porcelain"]), std::fs::read(Path::new(&s.root).join(".git/index")).unwrap()));
        assert!(git(&["for-each-ref"]).is_empty());
    }

    #[test]
    fn nested_repositories_run_nothing_and_do_not_get_in_the_way() {
        let (t, s, write, read) = project();
        let marker = t.path().canonicalize().unwrap().join("p/ran");
        let git = |dir: &str, a: &[&str]| {
            let d = Path::new(&s.root).join(dir);
            std::process::Command::new(if cfg!(windows) { "git" } else { "/usr/bin/git" }).arg("-C").arg(d).args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(a).output().unwrap()
        };
        write("lib/x", "x");
        write("empty [1]/y", "y");
        write("a", "1");
        for d in ["lib", "empty [1]"] {
            git(d, &["init", "-q"]);
        }
        git("lib", &["add", "."]);
        git("lib", &["commit", "-qm", "x"]);
        let evil = format!("touch '{}'; false", marker.display());
        git("lib", &["config", "core.fsmonitor", &evil]);
        git("lib", &["config", "filter.f.clean", &evil]);
        write("lib/.gitattributes", "* filter=f\n");
        let c = s.save("x").unwrap();
        write("lib/x", "changed");
        write("a", "2");
        s.save("y").unwrap();
        s.restore(&c.id).unwrap();
        assert!(!marker.exists(), "configuration of a nested repository was executed");
        assert_eq!(read("a").as_deref(), Some("1"));
        assert_eq!(read("lib/x").as_deref(), Some("changed"), "nested repositories are left alone");
        assert_eq!(read("empty [1]/y").as_deref(), Some("y"));
    }

    /// `HEARTH_PROJECT=<dir> cargo test -p hearth-git timing -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn timing() {
        let t = tempfile::tempdir().unwrap();
        let s = Store::open(&t.path().join("s"), &std::env::var("HEARTH_PROJECT").unwrap()).unwrap();
        for what in ["first", "again"] {
            let at = std::time::Instant::now();
            s.save(what).unwrap();
            println!("{what}: {:?}", at.elapsed());
        }
        println!("files: {}", split(&s.git(&["ls-files", "-z"], None).unwrap()).count());
    }

    #[test]
    fn old_checkpoints_go() {
        let (_t, s, write, _) = project();
        for i in 0..KEEP + 20 {
            // Made by hand: the point is the clean-up, not a hundred snapshots.
            let id = s.git(&["commit-tree", &s.git(&["write-tree"], None).unwrap().trim().to_string(), "-m", &format!("c{i}")], None).unwrap();
            s.git(&["update-ref", &format!("refs/checkpoints/{}", 1_700_000_000_000u64 + i as u64), id.trim()], None).unwrap();
        }
        write("a", "a");
        s.prune().unwrap();
        let l = s.list().unwrap();
        assert_eq!(l.len(), KEEP);
        assert_eq!(l[0].title, format!("c{}", KEEP + 19), "the newest stay");
    }

    #[test]
    fn ids_are_checked() {
        assert!(!valid_id("--help") && !valid_id("abc") && valid_id(&"a".repeat(40)));
    }
}
