//! Secrets in the login keychain via `/usr/bin/security`. nono reads its credentials itself
//! (service "nono"); Hearth only writes and deletes them. CI tokens use service "hearth-gitlab".

use hearth_core::settings::Credential;
use std::process::{Command, Stdio};

pub const NONO_SERVICE: &str = "nono";
pub const CI_SERVICE: &str = "hearth-gitlab";

/// `security` reads one command line of at most 4 KiB and silently cuts what is longer.
const MAX_LINE: usize = 4000;

/// An argument for a command line of `security -i`.
fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The command that adds the secret, or `None` if it can't be stored unchanged.
fn add_command(service: &str, account: &str, secret: &str, trusted_app: Option<&str>) -> Option<String> {
    if secret.is_empty() || !secret.chars().all(|c| c == ' ' || c.is_ascii_graphic()) {
        return None;
    }
    let label = format!("HearthIDEA ADE: {account}");
    let mut line = format!("add-generic-password -s {} -a {} -l {} -U", quoted(service), quoted(account), quoted(&label));
    if let Some(app) = trusted_app {
        line.push_str(&format!(" -T {}", quoted(app)));
    }
    line.push_str(&format!(" -w {}\n", quoted(secret)));
    (line.len() <= MAX_LINE).then_some(line)
}

/// Stores (replaces) a generic password. `trusted_app` may read it without a prompt
/// (the bundled nono for proxy credentials). The command goes to `security -i` on stdin,
/// which keeps the secret out of argv. (Its `-w` prompt would cut it after 128 characters.)
pub fn store(service: &str, account: &str, secret: &str, trusted_app: Option<&str>) -> bool {
    let Some(line) = add_command(service, account, secret, trusted_app) else { return false };
    let _ = delete(service, account);
    let mut cmd = Command::new("/usr/bin/security");
    cmd.arg("-i").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else { return false };
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(line.as_bytes());
    }
    let _ = child.wait();
    load(service, account).as_deref() == Some(secret)
}

/// Copies a secret an earlier version stored under another account name to the current one.
pub fn migrate_credential(name: &str) {
    let account = Credential::account_for(name);
    if exists(NONO_SERVICE, &account) {
        return;
    }
    if let Some(secret) = Credential::legacy_accounts(name).iter().find_map(|a| load(NONO_SERVICE, a)) {
        store(NONO_SERVICE, &account, &secret, None);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_command_quotes_and_limits() {
        let line = add_command("nono", "hearth_x", r#"a "b" \c"#, None).unwrap();
        assert!(line.ends_with("-w \"a \\\"b\\\" \\\\c\"\n"), "{line}");
        assert!(add_command("nono", "hearth_x", &"a".repeat(2000), None).is_some());
        assert!(add_command("nono", "hearth_x", &"a".repeat(5000), None).is_none(), "would be cut off");
        assert!(add_command("nono", "hearth_x", "a\nb", None).is_none(), "would start a second command");
        assert!(add_command("nono", "hearth_x", "pässword", None).is_none());
    }

    /// Touches the login keychain: `cargo test -p hearth-sandbox -- --ignored`.
    #[test]
    #[ignore]
    fn long_secrets_round_trip() {
        let secret = format!("{} \"q\" \\b $x", "A1=".repeat(100));
        assert!(store("hearth-selftest", "t", &secret, None));
        assert_eq!(load("hearth-selftest", "t"), Some(secret));
        assert!(delete("hearth-selftest", "t"));
    }
}
