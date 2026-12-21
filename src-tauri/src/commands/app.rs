use super::{HearthError, HearthResult, blocking};
use hearth_core::settings::SandboxSettings;
use hearth_core::share;
use std::io::Read;
use hearth_sandbox::{SandboxPurpose, keychain};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    home: String,
    support: String,
    nono: Option<String>,
    nono_version: String,
    agents: Vec<hearth_sandbox::AgentInfo>,
}

#[tauri::command]
pub async fn app_info() -> HearthResult<AppInfo> {
    blocking(|| AppInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        home: hearth_core::paths::home_str(),
        support: hearth_core::paths::support_str(),
        // Windows: the AppContainer helper takes nono's place.
        nono: if cfg!(windows) { hearth_sandbox::windows::helper_path() } else { hearth_sandbox::manager::locate_nono() }
            .map(|p| hearth_core::paths::to_slash(&p)),
        nono_version: hearth_sandbox::manager::NONO_VERSION.into(),
        agents: hearth_sandbox::AgentKind::ALL.iter().map(|k| k.info()).collect(),
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    current: String,
    latest: Option<String>,
    available: bool,
    download: String,
    /// Installed with `brew install --cask botgarten/tap/hearthidea-ade`: update with brew.
    homebrew: bool,
}

const FEED: &str = "https://github.com/botgarten/hearthidea-ade/releases/latest/download/latest-version.txt";

fn newer(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim().trim_start_matches('v').split(['.', '-']).map(|p| p.parse().unwrap_or(0)).take(3).collect()
    };
    parse(latest) > parse(current)
}

#[tauri::command]
pub async fn check_update() -> HearthResult<UpdateInfo> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("HIDE")
        .build()
        .map_err(|e| HearthError::Network(e.to_string()))?;
    let text = client.get(FEED).send().await.and_then(|r| r.error_for_status()).map_err(|e| HearthError::Network(e.to_string()))?;
    let latest = text.text().await.map_err(|e| HearthError::Network(e.to_string()))?.trim().chars().take(40).collect::<String>();
    let valid = latest.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') && !latest.is_empty();
    Ok(UpdateInfo {
        available: valid && newer(&latest, &current),
        latest: valid.then_some(latest),
        current,
        download: "https://github.com/botgarten/hearthidea-ade/releases/latest".into(),
        homebrew: ["/opt/homebrew/Caskroom/hearthidea-ade", "/usr/local/Caskroom/hearthidea-ade"].iter().any(|p| std::path::Path::new(p).is_dir()),
    })
}

#[tauri::command]
pub async fn sandbox_settings() -> HearthResult<SandboxSettings> {
    blocking(SandboxSettings::load).await
}

#[tauri::command]
pub async fn export_settings(path: String, preferences: serde_json::Map<String, serde_json::Value>) -> HearthResult<()> {
    blocking(move || {
        let shared = share::export(&SandboxSettings::load(), preferences, &hearth_core::paths::home_str());
        std::fs::write(path, serde_json::to_vec_pretty(&shared)?)?;
        Ok(())
    })
    .await?
}

/// Reads a shared settings file and returns what it would add; nothing is changed yet.
#[tauri::command]
pub async fn preview_settings_import(path: String) -> HearthResult<share::ImportPreview> {
    blocking(move || {
        let mut data = Vec::new();
        std::fs::File::open(path)?.take(share::MAX_BYTES + 1).read_to_end(&mut data)?;
        if data.len() as u64 > share::MAX_BYTES {
            return Err(HearthError::invalid("This is not a HIDE settings file."));
        }
        share::preview(&data, &SandboxSettings::load(), &hearth_core::paths::home_str(), &hearth_core::paths::support_str())
    })
    .await?
}

#[tauri::command]
pub async fn installed_jdks() -> HearthResult<Vec<hearth_core::env::Jdk>> {
    blocking(hearth_core::env::installed_jdks).await
}

/// `JAVA_HOME` of the login shell, used when a workspace has no JDK of its own.
#[tauri::command]
pub async fn default_jdk() -> HearthResult<Option<String>> {
    blocking(|| hearth_core::env::LOGIN_JAVA_HOME.clone()).await
}

#[tauri::command]
pub async fn save_sandbox_settings(settings: SandboxSettings) -> HearthResult<()> {
    let home = hearth_core::paths::home_str();
    let support = hearth_core::paths::support_str();
    for d in &settings.domains {
        if !SandboxSettings::valid_domain(d) {
            return Err(HearthError::invalid(format!("Invalid host: {d}")));
        }
    }
    for f in &settings.folders {
        if SandboxSettings::valid_folder(&f.path, &home, &support).is_some() {
            return Err(HearthError::invalid(format!("This folder can't be shared with the sandbox: {}", f.path)));
        }
    }
    for j in settings.projects.iter().filter_map(|p| p.jdk.as_ref()) {
        if !hearth_core::env::is_jdk_home(j) {
            return Err(HearthError::invalid(format!("Not a JDK (bin/java is missing): {j}")));
        }
    }
    for c in &settings.credentials {
        if !hearth_core::settings::Credential::valid_name(&c.name) {
            return Err(HearthError::invalid(format!("Invalid credential name: {}", c.name)));
        }
    }
    if settings.ports.iter().any(|p| !(1..=65535).contains(p)) {
        return Err(HearthError::invalid("Ports must be between 1 and 65535."));
    }
    blocking(move || settings.save()).await?
}

#[tauri::command]
pub async fn sandbox_profile(purpose: SandboxPurpose, directory: Option<String>) -> HearthResult<String> {
    blocking(move || hearth_sandbox::manager::preview_profile(purpose, directory)).await
}

fn account(name: &str) -> HearthResult<String> {
    if !hearth_core::settings::Credential::valid_name(name) {
        return Err(HearthError::invalid("Invalid credential name."));
    }
    Ok(hearth_core::settings::Credential::account_for(name))
}

#[tauri::command]
pub async fn credential_set(name: String, secret: String) -> HearthResult<()> {
    let acc = account(&name)?;
    if secret.trim().is_empty() || secret.trim().len() > 3500 {
        return Err(HearthError::invalid("Empty or too long secret."));
    }
    let ok = blocking(move || keychain::store(keychain::NONO_SERVICE, &acc, secret.trim(), None)).await?;
    if ok { Ok(()) } else { Err(HearthError::invalid("The keychain refused the secret.")) }
}

#[tauri::command]
pub async fn credential_delete(name: String) -> HearthResult<()> {
    let acc = account(&name)?;
    blocking(move || {
        keychain::delete(keychain::NONO_SERVICE, &acc);
        for old in hearth_core::settings::Credential::legacy_accounts(&name) {
            keychain::delete(keychain::NONO_SERVICE, &old);
        }
    })
    .await
}

#[tauri::command]
pub async fn credential_exists(name: String) -> HearthResult<bool> {
    let acc = account(&name)?;
    blocking(move || {
        keychain::migrate_credential(&name);
        keychain::exists(keychain::NONO_SERVICE, &acc)
    })
    .await
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions() {
        assert!(super::newer("2.0.1", "2.0.0-alpha.1"));
        assert!(!super::newer("0.17.1", "2.0.0"));
    }
}
