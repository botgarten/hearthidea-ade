//! Commits from a worktree inside the real nono sandbox (needs `Vendor/nono` or nono on the PATH):
//! `cargo test -p hearth-git --test worktree_sandbox -- --ignored --nocapture`.

#![cfg(target_os = "macos")]
use hearth_git::ops::{self, GitOperation};
use hearth_git::worktree;
use hearth_sandbox::manager::{CommandRequest, prepare_command};
use hearth_sandbox::policy::SandboxPurpose;
use hearth_sandbox::{AgentKind, worktrees};
use std::process::Command;

#[test]
#[ignore]
fn an_agent_commits_in_its_worktree_but_cannot_touch_the_repository_setup() {
    // Sandboxes only work below the home folder.
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target").canonicalize().unwrap();
    let t = tempfile::Builder::new().prefix("worktree-test").tempdir_in(base).unwrap();
    // SAFETY: the only test in this binary.
    unsafe { std::env::set_var("HEARTH_SUPPORT_DIR", t.path().join("support")) };
    let repo = t.path().join("shop");
    std::fs::create_dir_all(&repo).unwrap();
    let dir = repo.to_string_lossy().into_owned();
    let git = |d: &str, a: &[&str]| {
        let out = Command::new("/usr/bin/git").arg("-C").arg(d).args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(a).output().unwrap();
        assert!(out.status.success(), "{a:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    git(&dir, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("a"), "a").unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-qm", "first"]);
    let wt = worktree::create(&dir, "agent/test").unwrap();

    let run = |script: &str| {
        let l = prepare_command(CommandRequest {
            purpose: SandboxPurpose::Agent(AgentKind::Claude),
            root: &wt,
            cwd: None,
            script: script.into(),
            open_ports: vec![],
            git_hosts: vec![],
            extra_env: Default::default(),
        })
        .unwrap();
        assert!(l.sandboxed);
        let out = Command::new(&l.executable).args(&l.arguments).current_dir(&l.directory).env_clear().envs(&l.environment).output().unwrap();
        println!("$ {script}\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        out.status.success()
    };
    assert!(run("echo b > b && git add b && git -c user.name=a -c user.email=a@a commit -qm 'from the agent' && git status --short"));
    assert_eq!(git(&dir, &["log", "-1", "--format=%s", "agent/test"]), "from the agent");
    for f in ["config", "hooks/pre-commit", "HEAD"] {
        assert!(!run(&format!("echo x >> '{dir}/.git/{f}'")), "{f} must stay read-only");
    }
    assert!(!run(&format!("echo x > '{dir}/a'")), "the project itself stays untouched");

    // HIDE's own commit, and the merge back in the project.
    std::fs::write(format!("{wt}/c"), "c").unwrap();
    git(&wt, &["add", "c"]);
    let r = ops::run(&GitOperation::Commit { message: "from HIDE".into(), amend: false }, &wt);
    if r.output.contains("user.name") {
        println!("skipped: no global Git identity");
    } else {
        assert!(r.ok, "{}", r.output);
        assert_eq!(git(&dir, &["log", "-1", "--format=%s", "agent/test"]), "from HIDE");
        let r = ops::run(&GitOperation::Merge { branch: "agent/test".into() }, &dir);
        assert!(r.ok, "{}", r.output);
        assert!(repo.join("b").exists() && repo.join("c").exists());
    }
    worktree::remove(&worktrees::of(&wt).unwrap().path, false).unwrap();
}
