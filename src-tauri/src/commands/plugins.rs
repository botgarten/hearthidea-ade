//! Agent plugin marketplace (`hearth-plugins`). Network and file work runs off the main thread.

use super::{HearthResult, blocking};
use hearth_plugins as plugins;
use hearth_sandbox::AgentKind;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginCatalog {
    marketplaces: Vec<plugins::MarketplaceView>,
    plugins: Vec<plugins::CatalogEntry>,
    installed: Vec<plugins::InstalledView>,
    supported_agents: Vec<AgentKind>,
}

fn snapshot() -> PluginCatalog {
    PluginCatalog {
        marketplaces: plugins::marketplaces(),
        plugins: plugins::catalog(),
        installed: plugins::installed(),
        supported_agents: plugins::SUPPORTED_AGENTS.to_vec(),
    }
}

/// Everything the Plugins page shows; fetches marketplaces that were never fetched.
#[tauri::command]
pub async fn plugin_catalog(fetch_missing: Option<bool>) -> HearthResult<PluginCatalog> {
    blocking(move || {
        plugins::clean_staging();
        if fetch_missing != Some(false) {
            for name in plugins::unfetched() {
                let _ = plugins::refresh_marketplace(&name);
            }
        }
        snapshot()
    })
    .await
}

#[tauri::command]
pub async fn plugin_marketplace_add(source: String) -> HearthResult<PluginCatalog> {
    blocking(move || plugins::add_marketplace(&source).map(|_| snapshot())).await?
}

#[tauri::command]
pub async fn plugin_marketplace_refresh(name: Option<String>) -> HearthResult<PluginCatalog> {
    blocking(move || {
        let names = match name {
            Some(n) => vec![n],
            None => plugins::marketplaces().into_iter().filter(|m| !m.local).map(|m| m.name).collect(),
        };
        for n in names {
            plugins::refresh_marketplace(&n)?;
        }
        Ok(snapshot())
    })
    .await?
}

#[tauri::command]
pub async fn plugin_marketplace_remove(name: String) -> HearthResult<PluginCatalog> {
    blocking(move || plugins::remove_marketplace(&name).map(|_| snapshot())).await?
}

#[tauri::command]
pub async fn plugin_preview(marketplace: String, name: String) -> HearthResult<plugins::Preview> {
    blocking(move || plugins::preview(&marketplace, &name)).await?
}

#[tauri::command]
pub async fn plugin_preview_discard(staging_id: String) -> HearthResult<()> {
    blocking(move || plugins::discard_preview(&staging_id)).await?
}

#[tauri::command]
pub async fn plugin_install(staging_id: String, agents: Vec<AgentKind>) -> HearthResult<PluginCatalog> {
    blocking(move || plugins::install(&staging_id, agents).map(|_| snapshot())).await?
}

#[tauri::command]
pub async fn plugin_set_agents(id: String, agents: Vec<AgentKind>) -> HearthResult<PluginCatalog> {
    blocking(move || plugins::set_agents(&id, agents).map(|_| snapshot())).await?
}

#[tauri::command]
pub async fn plugin_uninstall(id: String) -> HearthResult<PluginCatalog> {
    blocking(move || plugins::uninstall(&id).map(|_| snapshot())).await?
}
