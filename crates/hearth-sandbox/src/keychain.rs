//! Secrets in the login keychain via `/usr/bin/security`. nono reads its credentials itself
//! (service "nono"); Hearth only writes and deletes them. CI tokens use service "hearth-gitlab".

use std::process::{Command, Stdio};

pub const NONO_SERVICE: &str = "nono";
pub const CI_SERVICE: &str = "hearth-gitlab";

/// Stores (replaces) a generic password. `trusted_app` may read it without a prompt
/// (the bundled nono for proxy credentials).
pub fn store(service: &str, account: &str, secret: &str, trusted_app: Option<&str>) -> bool {
    let _ = delete(service, account);
    let label = format!("HearthIDEA ADE: {account}");
    let mut cmd = Command::new("/usr/bin/security");
    cmd.args(["add-generic-password", "-s", service, "-a", account, "-l", &label, "-U"]);
    if let Some(app) = trusted_app {
        cmd.args(["-T", app]);
    }
    // `-w` last without a value makes security prompt on stdin, keeping the secret out of argv.
    cmd.arg("-w");
    cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else { return false };
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = writeln!(stdin, "{secret}");
        let _ = writeln!(stdin, "{secret}");
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
}

pub fn load(service: &str, account: &str) -> Option<String> {
    let out = Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", service, "-a", account, "-w"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim_end_matches('\n').to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub fn exists(service: &str, account: &str) -> bool {
    Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", service, "-a", account])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn delete(service: &str, account: &str) -> bool {
    Command::new("/usr/bin/security")
        .args(["delete-generic-password", "-s", service, "-a", account])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}
