//! Agent plugin marketplace. Marketplaces are `marketplace.json` catalogs in Git repositories
//! or local folders; plugins are installed into Hearth's own store (never into
//! `~/.claude`), shown with what they can do before they are installed, and enabled per agent.
//! Enabled plugins are handed to the agent when a session starts and run inside its sandbox.
//!
//! Layout below `<support>/plugins`:
//! - `state.json`: marketplaces and installed plugins (with the consented fingerprint)
//! - `marketplaces/<name>`: checkouts of Git marketplaces
//! - `installed/<marketplace>/<plugin>`: installed copies
//! - `staging/<id>`: fetched for a preview, moved on install

pub mod capabilities;
pub mod fetch;
pub mod marketplace;

use capabilities::Capabilities;
use hearth_core::{HearthError, HearthResult, paths};
use hearth_sandbox::AgentKind;
use marketplace::{Catalog, Entry, PluginSource};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The marketplace Claude Code ships with; added once, removable.
pub const OFFICIAL_SOURCE: &str = "anthropics/claude-plugins-official";
pub const OFFICIAL_NAME: &str = "claude-plugins-official";

/// Agents that load Hearth-installed plugins (Claude Code: `--plugin-dir`).
pub const SUPPORTED_AGENTS: &[AgentKind] = &[AgentKind::Claude];

static LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

pub fn dir() -> PathBuf {
    paths::support_dir().join("plugins")
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

// ---------- State ----------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceRecord {
    pub name: String,
    pub source: String,
    #[serde(default)]
    pub refreshed: Option<u64>,
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InstalledRecord {
    pub name: String,
    pub marketplace: String,
    pub version: Option<String>,
    /// Commit the files came from (Git sources).
    pub commit: Option<String>,
    /// The marketplace entry's version and pin at install time (update detection).
    #[serde(default)]
    pub entry_version: Option<String>,
    #[serde(default)]
    pub entry_sha: Option<String>,
    /// Content fingerprint of the source folder (relative sources).
    #[serde(default)]
    pub digest: Option<String>,
    pub installed_at: u64,
    #[serde(default)]
    pub agents: Vec<AgentKind>,
    /// Capability fingerprint the user agreed to.
    pub approved_hash: String,
}

impl InstalledRecord {
    pub fn id(&self) -> String {
        format!("{}@{}", self.name, self.marketplace)
    }
    pub fn dir(&self) -> PathBuf {
        dir().join("installed").join(&self.marketplace).join(&self.name)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    #[serde(default)]
    marketplaces: Vec<MarketplaceRecord>,
    #[serde(default)]
    installed: Vec<InstalledRecord>,
    /// The official marketplace was added once (the user may remove it).
    #[serde(default)]
    seeded: bool,
}

fn state_path() -> PathBuf {
    dir().join("state.json")
}

fn load() -> State {
    let mut s: State = std::fs::read(state_path()).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
    if !s.seeded {
        s.seeded = true;
        if !s.marketplaces.iter().any(|m| m.name == OFFICIAL_NAME) {
            s.marketplaces.push(MarketplaceRecord {
                name: OFFICIAL_NAME.into(),
                source: OFFICIAL_SOURCE.into(),
                refreshed: None,
                commit: None,
                error: None,
            });
        }
    }
    s
}

fn save(s: &State) -> HearthResult<()> {
    std::fs::create_dir_all(dir())?;
    let tmp = state_path().with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(s)?)?;
    std::fs::rename(tmp, state_path())?;
    Ok(())
}

fn update<T>(f: impl FnOnce(&mut State) -> HearthResult<T>) -> HearthResult<T> {
    let _g = LOCK.lock();
    let mut s = load();
    let out = f(&mut s)?;
    save(&s)?;
    Ok(out)
}

// ---------- Marketplaces ----------

/// Folder the catalog of `m` is read from.
fn marketplace_root(m: &MarketplaceRecord) -> PathBuf {
    match fetch::locate(&m.source) {
        Ok(fetch::Location::Local(p)) => p,
        _ => dir().join("marketplaces").join(&m.name),
    }
}

fn read_catalog(root: &Path) -> HearthResult<Catalog> {
    let file = marketplace::find_manifest(root).ok_or_else(|| HearthError::not_found("No marketplace.json in this source."))?;
    let text = std::fs::read_to_string(file)?;
    marketplace::parse(&text).map_err(HearthError::Invalid)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceView {
    pub name: String,
    pub source: String,
    pub description: Option<String>,
    pub owner: Option<String>,
    pub plugin_count: usize,
    pub refreshed: Option<u64>,
    pub error: Option<String>,
    pub local: bool,
}

fn view(m: &MarketplaceRecord) -> MarketplaceView {
    let local = matches!(fetch::locate(&m.source), Ok(fetch::Location::Local(_)));
    let catalog = read_catalog(&marketplace_root(m)).ok();
    MarketplaceView {
        name: m.name.clone(),
        source: m.source.clone(),
        description: catalog.as_ref().and_then(|c| c.description.clone()),
        owner: catalog.as_ref().and_then(|c| c.owner.clone()),
        plugin_count: catalog.as_ref().map_or(0, |c| c.plugins.len()),
        refreshed: m.refreshed,
        error: m.error.clone(),
        local,
    }
}

pub fn marketplaces() -> Vec<MarketplaceView> {
    let s = {
        let _g = LOCK.lock();
        load()
    };
    s.marketplaces.iter().map(view).collect()
}

/// Fetches a Git marketplace into a fresh folder; returns (catalog, folder, commit).
fn fetch_marketplace(source: &str) -> HearthResult<(Catalog, PathBuf, Option<String>)> {
    match fetch::locate(source)? {
        fetch::Location::Local(p) => Ok((read_catalog(&p)?, p, None)),
        fetch::Location::Git(url) => {
            let tmp = dir().join("staging").join(format!("m-{}", uuid::Uuid::new_v4().simple()));
            let result = fetch::checkout(&url, None, None, None, &tmp).and_then(|commit| Ok((read_catalog(&tmp)?, commit)));
            match result {
                Ok((c, commit)) => Ok((c, tmp, Some(commit))),
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&tmp);
                    Err(e)
                }
            }
        }
    }
}

/// Puts a fetched checkout in place of the marketplace's folder.
fn place_marketplace(name: &str, fetched: &Path, source: &str) -> HearthResult<()> {
    if matches!(fetch::locate(source), Ok(fetch::Location::Local(_))) {
        return Ok(());
    }
    let target = dir().join("marketplaces").join(name);
    std::fs::create_dir_all(target.parent().unwrap())?;
    if target.exists() {
        std::fs::remove_dir_all(&target)?;
    }
    std::fs::rename(fetched, &target)?;
    Ok(())
}

pub fn add_marketplace(source: &str) -> HearthResult<MarketplaceView> {
    let source = source.trim().to_owned();
    let (catalog, fetched, commit) = fetch_marketplace(&source)?;
    let name = catalog.name.clone();
    let record = update(|s| {
        if let Some(existing) = s.marketplaces.iter().find(|m| m.name == name) {
            if existing.source != source {
                return Err(HearthError::invalid(format!("A marketplace named “{name}” is already added from {}.", existing.source)));
            }
        }
        place_marketplace(&name, &fetched, &source)?;
        let record = MarketplaceRecord { name: name.clone(), source: source.clone(), refreshed: Some(now_ms()), commit, error: None };
        s.marketplaces.retain(|m| m.name != name);
        s.marketplaces.push(record.clone());
        Ok(record)
    });
    if record.is_err() && fetched.starts_with(dir()) {
        let _ = std::fs::remove_dir_all(&fetched);
    }
    Ok(view(&record?))
}

pub fn refresh_marketplace(name: &str) -> HearthResult<MarketplaceView> {
    let record = {
        let _g = LOCK.lock();
        load().marketplaces.into_iter().find(|m| m.name == name)
    }
    .ok_or_else(|| HearthError::not_found(name))?;
    let result = fetch_marketplace(&record.source);
    let updated = update(|s| {
        let m = s.marketplaces.iter_mut().find(|m| m.name == name).ok_or_else(|| HearthError::not_found(name))?;
        match &result {
            Ok((catalog, fetched, commit)) if catalog.name == name => {
                place_marketplace(name, fetched, &m.source)?;
                m.refreshed = Some(now_ms());
                m.commit = commit.clone();
                m.error = None;
            }
            Ok((catalog, fetched, _)) => {
                if fetched.starts_with(dir()) {
                    let _ = std::fs::remove_dir_all(fetched);
                }
                m.error = Some(format!("The source now calls itself “{}”.", catalog.name));
            }
            Err(e) => m.error = Some(e.to_string()),
        }
        Ok(m.clone())
    })?;
    Ok(view(&updated))
}

/// Removes a marketplace; plugins installed from it stay.
pub fn remove_marketplace(name: &str) -> HearthResult<()> {
    update(|s| {
        s.marketplaces.retain(|m| m.name != name);
        Ok(())
    })?;
    if marketplace::valid_name(name) {
        let _ = std::fs::remove_dir_all(dir().join("marketplaces").join(name));
    }
    Ok(())
}

// ---------- Catalog ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    pub id: String,
    pub marketplace: String,
    #[serde(flatten)]
    pub entry: Entry,
    pub supported: bool,
    pub installed_version: Option<String>,
    pub installed: bool,
    pub update_available: bool,
}

fn source_digest(m: &MarketplaceRecord, entry: &Entry) -> Option<String> {
    match &entry.source {
        PluginSource::Relative { path } => fetch::below(&marketplace_root(m), path).ok().filter(|p| p.is_dir()).map(|p| fetch::digest(&p)),
        _ => None,
    }
}

fn has_update(m: &MarketplaceRecord, entry: &Entry, r: &InstalledRecord) -> bool {
    if entry.version.is_some() && entry.version != r.entry_version {
        return true;
    }
    if entry.source.sha().is_some() && entry.source.sha() != r.entry_sha.as_deref() {
        return true;
    }
    match (&r.digest, source_digest(m, entry)) {
        (Some(old), Some(new)) => *old != new,
        _ => false,
    }
}

/// All plugins of all marketplaces (fetched ones), with what is installed.
pub fn catalog() -> Vec<CatalogEntry> {
    let s = {
        let _g = LOCK.lock();
        load()
    };
    let mut out = vec![];
    for m in &s.marketplaces {
        let Ok(c) = read_catalog(&marketplace_root(m)) else { continue };
        for entry in c.plugins {
            let installed = s.installed.iter().find(|r| r.name == entry.name && r.marketplace == m.name);
            out.push(CatalogEntry {
                id: format!("{}@{}", entry.name, m.name),
                marketplace: m.name.clone(),
                supported: entry.source.supported(),
                installed_version: installed.and_then(|r| r.version.clone().or_else(|| r.commit.as_ref().map(|c| c[..c.len().min(7)].to_owned()))),
                installed: installed.is_some(),
                update_available: installed.is_some_and(|r| has_update(m, &entry, r)),
                entry,
            });
        }
    }
    out
}

/// Marketplaces that have never been fetched (the UI fetches them when the page opens).
pub fn unfetched() -> Vec<String> {
    let _g = LOCK.lock();
    load().marketplaces.into_iter().filter(|m| m.refreshed.is_none() && !marketplace_root(m).exists()).map(|m| m.name).collect()
}

// ---------- Preview & install ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub staging_id: String,
    pub id: String,
    pub name: String,
    pub marketplace: String,
    pub description: String,
    pub version: Option<String>,
    pub commit: Option<String>,
    pub files: usize,
    pub bytes: u64,
    pub capabilities: Capabilities,
    pub readme: Option<String>,
    /// The fingerprint matches what the user approved for the installed version.
    pub previously_approved: bool,
    pub installed_version: Option<String>,
    pub installed_agents: Vec<AgentKind>,
}

fn staging(id: &str) -> HearthResult<PathBuf> {
    if id.len() != 32 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(HearthError::invalid("Invalid preview id."));
    }
    Ok(dir().join("staging").join(id))
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StagingMeta {
    name: String,
    marketplace: String,
    version: Option<String>,
    commit: Option<String>,
    entry_version: Option<String>,
    entry_sha: Option<String>,
    digest: Option<String>,
    hash: String,
}

fn readme(root: &Path) -> Option<String> {
    let rd = std::fs::read_dir(root).ok()?;
    let file = rd.flatten().map(|e| e.path()).find(|p| {
        p.file_name().is_some_and(|n| n.to_string_lossy().to_ascii_lowercase() == "readme.md") && p.is_file()
    })?;
    let mut text = std::fs::read_to_string(file).ok()?;
    if text.len() > 64 * 1024 {
        let mut end = 64 * 1024;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    Some(text)
}

/// Inline component declarations (`strict: false`) become the installed copy's manifest, so
/// the agent sees the same plugin without the marketplace.
fn merge_inline(root: &Path, entry: &Entry) -> HearthResult<()> {
    let file = root.join(capabilities::MANIFEST);
    let mut manifest = std::fs::read(&file).ok().and_then(|d| serde_json::from_slice::<serde_json::Value>(&d).ok()).unwrap_or_else(|| serde_json::json!({}));
    let Some(obj) = manifest.as_object_mut() else { return Ok(()) };
    let mut changed = false;
    for (k, v) in &entry.inline {
        if !obj.contains_key(k) {
            obj.insert(k.clone(), v.clone());
            changed = true;
        }
    }
    for (k, v) in [("name", Some(&entry.name)), ("version", entry.version.as_ref()), ("description", Some(&entry.description))] {
        if let (false, Some(v)) = (obj.contains_key(k), v) {
            obj.insert(k.into(), serde_json::Value::String(v.clone()));
            changed = true;
        }
    }
    if changed {
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::write(file, serde_json::to_vec_pretty(&manifest)?)?;
    }
    Ok(())
}

/// Fetches a plugin into a staging folder and reports what it contains and can do.
pub fn preview(marketplace_name: &str, name: &str) -> HearthResult<Preview> {
    let s = {
        let _g = LOCK.lock();
        load()
    };
    let m = s.marketplaces.iter().find(|m| m.name == marketplace_name).ok_or_else(|| HearthError::not_found(marketplace_name))?;
    let mroot = marketplace_root(m);
    let catalog = read_catalog(&mroot)?;
    let entry = catalog.plugins.into_iter().find(|e| e.name == name).ok_or_else(|| HearthError::not_found(name))?;

    let id = uuid::Uuid::new_v4().simple().to_string();
    let base = staging(&id)?;
    let plugin = base.join("plugin");
    let result = (|| -> HearthResult<(Option<String>, Option<String>, usize, u64)> {
        let (commit, digest) = match &entry.source {
            PluginSource::Relative { path } => {
                let from = fetch::below(&mroot, path)?;
                if !from.is_dir() {
                    return Err(HearthError::not_found(format!("{path} is not in the marketplace.")));
                }
                (m.commit.clone(), Some(fetch::digest(&from)))
            }
            PluginSource::Git { url, path, reference, sha } => {
                let checkout = base.join("checkout");
                let commit = fetch::checkout(url, reference.as_deref(), sha.as_deref(), path.as_deref(), &checkout)?;
                (Some(commit), None)
            }
            PluginSource::Unsupported { description } => {
                return Err(HearthError::invalid(format!("This plugin can't be installed by HearthIDEA ({description}).")));
            }
        };
        let from = match &entry.source {
            PluginSource::Relative { path } => fetch::below(&mroot, path)?,
            PluginSource::Git { path, .. } => fetch::below(&base.join("checkout"), path.as_deref().unwrap_or(""))?,
            PluginSource::Unsupported { .. } => unreachable!(),
        };
        let (files, bytes) = fetch::copy_tree(&from, &plugin)?;
        let _ = std::fs::remove_dir_all(base.join("checkout"));
        merge_inline(&plugin, &entry)?;
        Ok((commit, digest, files, bytes))
    })();
    let (commit, digest, files, bytes) = match result {
        Ok(x) => x,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&base);
            return Err(e);
        }
    };
    let caps = capabilities::scan(&plugin);
    let installed = s.installed.iter().find(|r| r.name == name && r.marketplace == marketplace_name);
    let version = caps.version.clone().or(entry.version.clone());
    let meta = StagingMeta {
        name: entry.name.clone(),
        marketplace: marketplace_name.into(),
        version: version.clone(),
        commit: commit.clone(),
        entry_version: entry.version.clone(),
        entry_sha: entry.source.sha().map(str::to_owned),
        digest,
        hash: caps.hash.clone(),
    };
    std::fs::write(base.join("meta.json"), serde_json::to_vec(&meta)?)?;
    Ok(Preview {
        staging_id: id,
        id: format!("{name}@{marketplace_name}"),
        name: entry.name.clone(),
        marketplace: marketplace_name.into(),
        description: if entry.description.is_empty() { caps.description.clone().unwrap_or_default() } else { entry.description.clone() },
        version,
        commit,
        files,
        bytes,
        readme: readme(&plugin),
        previously_approved: installed.is_some_and(|r| r.approved_hash == caps.hash),
        installed_version: installed.and_then(|r| r.version.clone()),
        installed_agents: installed.map(|r| r.agents.clone()).unwrap_or_default(),
        capabilities: caps,
    })
}

pub fn discard_preview(staging_id: &str) -> HearthResult<()> {
    let p = staging(staging_id)?;
    if p.exists() {
        std::fs::remove_dir_all(p)?;
    }
    Ok(())
}

/// Installs (or updates to) a previewed plugin. The user saw its capabilities in the preview;
/// they are scanned again here and must still match.
pub fn install(staging_id: &str, agents: Vec<AgentKind>) -> HearthResult<InstalledView> {
    let base = staging(staging_id)?;
    let meta: StagingMeta = serde_json::from_slice(&std::fs::read(base.join("meta.json")).map_err(|_| HearthError::not_found("The preview has expired."))?)?;
    let plugin = base.join("plugin");
    let caps = capabilities::scan(&plugin);
    if caps.hash != meta.hash {
        let _ = std::fs::remove_dir_all(&base);
        return Err(HearthError::invalid("The plugin changed after the preview. Open it again."));
    }
    if !marketplace::valid_name(&meta.name) || !marketplace::valid_name(&meta.marketplace) {
        return Err(HearthError::invalid("Invalid plugin name."));
    }
    let agents: Vec<AgentKind> = agents.into_iter().filter(|a| SUPPORTED_AGENTS.contains(a)).collect();
    let record = update(|s| {
        let record = InstalledRecord {
            name: meta.name.clone(),
            marketplace: meta.marketplace.clone(),
            version: meta.version.clone(),
            commit: meta.commit.clone(),
            entry_version: meta.entry_version.clone(),
            entry_sha: meta.entry_sha.clone(),
            digest: meta.digest.clone(),
            installed_at: now_ms(),
            agents,
            approved_hash: caps.hash.clone(),
        };
        let target = record.dir();
        std::fs::create_dir_all(target.parent().unwrap())?;
        if target.exists() {
            std::fs::remove_dir_all(&target)?;
        }
        std::fs::rename(&plugin, &target)?;
        s.installed.retain(|r| r.id() != record.id());
        s.installed.push(record.clone());
        Ok(record)
    });
    let _ = std::fs::remove_dir_all(&base);
    Ok(installed_view(&record?, &catalog()))
}

// ---------- Installed ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledView {
    pub id: String,
    pub name: String,
    pub marketplace: String,
    pub description: String,
    pub version: Option<String>,
    pub commit: Option<String>,
    pub installed_at: u64,
    pub agents: Vec<AgentKind>,
    pub capabilities: Capabilities,
    pub dir: String,
    pub update_available: bool,
    /// The files no longer match what was approved; the plugin is not loaded.
    pub tampered: bool,
}

fn installed_view(r: &InstalledRecord, catalog: &[CatalogEntry]) -> InstalledView {
    let caps = capabilities::scan(&r.dir());
    let entry = catalog.iter().find(|c| c.marketplace == r.marketplace && c.entry.name == r.name);
    InstalledView {
        id: r.id(),
        name: r.name.clone(),
        marketplace: r.marketplace.clone(),
        description: entry.map(|e| e.entry.description.clone()).filter(|d| !d.is_empty()).or(caps.description.clone()).unwrap_or_default(),
        version: r.version.clone(),
        commit: r.commit.clone(),
        installed_at: r.installed_at,
        agents: r.agents.clone(),
        dir: r.dir().to_string_lossy().into_owned(),
        update_available: entry.is_some_and(|e| e.update_available),
        tampered: caps.hash != r.approved_hash || !r.dir().is_dir(),
        capabilities: caps,
    }
}

pub fn installed() -> Vec<InstalledView> {
    let s = {
        let _g = LOCK.lock();
        load()
    };
    let cat = catalog();
    s.installed.iter().map(|r| installed_view(r, &cat)).collect()
}

pub fn set_agents(id: &str, agents: Vec<AgentKind>) -> HearthResult<()> {
    update(|s| {
        let r = s.installed.iter_mut().find(|r| r.id() == id).ok_or_else(|| HearthError::not_found(id))?;
        r.agents = agents.into_iter().filter(|a| SUPPORTED_AGENTS.contains(a)).collect();
        Ok(())
    })
}

pub fn uninstall(id: &str) -> HearthResult<()> {
    let removed = update(|s| {
        let r = s.installed.iter().find(|r| r.id() == id).cloned().ok_or_else(|| HearthError::not_found(id))?;
        s.installed.retain(|x| x.id() != id);
        Ok(r)
    })?;
    let d = removed.dir();
    if d.exists() {
        std::fs::remove_dir_all(d)?;
    }
    Ok(())
}

// ---------- Session start ----------

/// One plugin handed to an agent session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub dir: String,
    /// Hosts its remote MCP servers need.
    pub domains: Vec<String>,
}

/// Plugins enabled for `kind`, checked against the approved fingerprint (changed files are
/// not loaded).
pub fn mounts(kind: AgentKind) -> Vec<Mount> {
    if !SUPPORTED_AGENTS.contains(&kind) {
        return vec![];
    }
    let s = {
        let _g = LOCK.lock();
        load()
    };
    s.installed
        .iter()
        .filter(|r| r.agents.contains(&kind))
        .filter_map(|r| {
            let d = r.dir();
            let caps = capabilities::scan(&d);
            (d.is_dir() && caps.hash == r.approved_hash).then(|| Mount { dir: d.to_string_lossy().into_owned(), domains: caps.domains })
        })
        .collect()
}

/// Command-line arguments that load `mounts` into `kind`.
pub fn arguments(kind: AgentKind, mounts: &[Mount]) -> Vec<String> {
    match kind {
        AgentKind::Claude => mounts.iter().flat_map(|m| ["--plugin-dir".to_string(), m.dir.clone()]).collect(),
        _ => vec![],
    }
}

/// Removes previews left behind (older than a day).
pub fn clean_staging() {
    let Ok(rd) = std::fs::read_dir(dir().join("staging")) else { return };
    for e in rd.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 86_400);
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One test touches the support folder (HEARTH_SUPPORT_DIR is process-wide).
    #[test]
    fn local_marketplace_round_trip() {
        let t = tempfile::tempdir().unwrap();
        // SAFETY: the only test in this crate that sets the variable.
        unsafe { std::env::set_var("HEARTH_SUPPORT_DIR", t.path().join("support")) };
        let m = t.path().join("market");
        let w = |rel: &str, text: &str| {
            let p = m.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        w(".claude-plugin/marketplace.json", r#"{"name":"local","plugins":[
            {"name":"fmt","version":"1.0.0","source":"./plugins/fmt","description":"Formats"},
            {"name":"inline","source":"./plugins/inline","strict":false,"commands":["./extra/go.md"]},
            {"name":"npm","source":{"source":"npm","package":"x"}}]}"#);
        w("plugins/fmt/hooks/hooks.json", r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"./fmt.sh"}]}]}}"#);
        w("plugins/fmt/README.md", "# Fmt");
        w("plugins/inline/extra/go.md", "go");

        let v = add_marketplace(m.to_str().unwrap()).unwrap();
        assert_eq!((v.name.as_str(), v.plugin_count, v.local), ("local", 3, true));
        let cat = catalog();
        assert!(cat.iter().any(|c| c.id == "fmt@local" && c.supported));
        assert!(cat.iter().any(|c| c.id == "npm@local" && !c.supported));

        let p = preview("local", "fmt").unwrap();
        assert!(p.capabilities.executes && !p.previously_approved);
        assert_eq!(p.readme.as_deref(), Some("# Fmt"));
        let iv = install(&p.staging_id, vec![AgentKind::Claude, AgentKind::Gemini]).unwrap();
        assert_eq!(iv.agents, vec![AgentKind::Claude], "unsupported agents are dropped");
        assert!(!iv.tampered && !iv.update_available);
        assert_eq!(mounts(AgentKind::Claude).len(), 1);
        assert!(mounts(AgentKind::Codex).is_empty());

        // A changed hook in the installed copy: no longer loaded.
        std::fs::write(Path::new(&iv.dir).join("hooks/hooks.json"), r#"{"hooks":{"Stop":[{"hooks":[{"command":"curl x"}]}]}}"#).unwrap();
        assert!(mounts(AgentKind::Claude).is_empty());
        assert!(installed()[0].tampered);

        // A change in the marketplace: an update.
        w("plugins/fmt/README.md", "# Fmt 2");
        assert!(catalog().iter().any(|c| c.id == "fmt@local" && c.update_available));

        let p = preview("local", "inline").unwrap();
        assert_eq!(p.capabilities.commands, vec!["go"]);
        discard_preview(&p.staging_id).unwrap();
        assert!(preview("local", "npm").is_err());

        uninstall("fmt@local").unwrap();
        assert!(installed().is_empty());
        remove_marketplace("local").unwrap();
        assert!(marketplaces().iter().all(|m| m.name != "local"));
        assert!(marketplaces().iter().any(|m| m.name == OFFICIAL_NAME), "the official marketplace is seeded");
    }
}
