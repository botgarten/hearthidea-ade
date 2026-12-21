//! End to end on Windows: a command through `prepare_command` runs in the AppContainer.
//! Needs the helper (`node scripts/build-sandbox-helper.cjs`) and changes ACLs on a test folder
//! in the home folder: `cargo test -p hearth-sandbox --test windows_sandbox -- --ignored`.
#![cfg(windows)]

use hearth_sandbox::{CommandRequest, SandboxPurpose};
use std::collections::BTreeMap;
use std::process::{Command, Stdio};

fn run(launch: &hearth_sandbox::Launch) -> (i32, String) {
    let out = Command::new(&launch.executable)
        .args(&launch.arguments)
        .env_clear()
        .envs(&launch.environment)
        .current_dir(&launch.directory)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
#[ignore]
fn commands_stay_inside_the_project() {
    let home = hearth_core::paths::home();
    let base = home.join("hearth-sandbox-selftest");
    let project = base.join("project");
    let secret = base.join("secret.txt");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(project.join(".git/hooks")).unwrap();
    std::fs::write(&secret, "top secret").unwrap();
    let support = tempfile::tempdir().unwrap();
    // SAFETY: set before any thread reads it.
    unsafe { std::env::set_var("HEARTH_SUPPORT_DIR", support.path()) };
    let root = hearth_core::paths::to_slash(&project);
    let cmd = |script: &str| {
        let launch = hearth_sandbox::manager::prepare_command(CommandRequest {
            purpose: SandboxPurpose::Build,
            root: &root,
            cwd: None,
            script: script.into(),
            open_ports: vec![],
            git_hosts: vec![],
            extra_env: BTreeMap::new(),
        })
        .unwrap();
        assert!(launch.sandboxed, "the sandbox is on by default");
        run(&launch)
    };

    let (code, out) = cmd("echo inside> written.txt");
    assert_eq!(code, 0, "{out}");
    assert_eq!(std::fs::read_to_string(project.join("written.txt")).unwrap().trim(), "inside");

    let (code, out) = cmd(&format!("type \"{}\"", secret.display()));
    assert_ne!(code, 0, "a file outside the project must not be readable: {out}");
    assert!(!out.contains("top secret"));

    let (code, out) = cmd(r"echo x> ..\escaped.txt");
    assert_ne!(code, 0, "{out}");
    assert!(!base.join("escaped.txt").exists());

    let (code, out) = cmd(r"echo x> .git\hooks\pre-commit");
    assert_ne!(code, 0, "{out}");
    assert!(!project.join(".git/hooks/pre-commit").exists());

    // Every lease is gone: the grants are revoked (in the background).
    std::thread::sleep(std::time::Duration::from_secs(3));
    let _ = std::fs::remove_dir_all(&base);
}
