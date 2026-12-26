//! Language servers for editor completion (`hearth-lsp`). Paths from the UI are project-relative.

use super::{HearthResult, blocking, root};
use crate::state::AppState;
use hearth_core::HearthError;
use hearth_lsp::{Completions, ServerId, ServerStatus, servers};
use serde_json::Value;
use tauri::State;

fn abs(root: &str, rel: &str) -> HearthResult<String> {
    hearth_core::paths::safe_relative(root, rel)
        .map(|p| p.to_string_lossy().into_owned())
        .ok_or_else(|| HearthError::invalid("Path outside the project."))
}

/// The editor opened or changed a file; starts its server in the background.
#[tauri::command]
pub fn lsp_change(
    state: State<'_, AppState>,
    directory: String,
    path: String,
    version: i64,
    text: String,
) -> HearthResult<()> {
    let r = root(&directory)?;
    let p = abs(&r, &path)?;
    let lsp = state.lsp.clone();
    tauri::async_runtime::spawn(async move { lsp.change(&r, &p, version, text).await });
    Ok(())
}

#[tauri::command]
pub fn lsp_saved(state: State<'_, AppState>, directory: String, path: String) -> HearthResult<()> {
    let r = root(&directory)?;
    state.lsp.saved(&r, &abs(&r, &path)?);
    Ok(())
}

#[tauri::command]
pub fn lsp_close(state: State<'_, AppState>, directory: String, path: String) -> HearthResult<()> {
    let r = root(&directory)?;
    state.lsp.close(&r, &abs(&r, &path)?);
    Ok(())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn lsp_complete(
    state: State<'_, AppState>,
    directory: String,
    path: String,
    version: i64,
    text: String,
    line: u32,
    character: u32,
    trigger: Option<String>,
) -> HearthResult<Completions> {
    let r = root(&directory)?;
    let p = abs(&r, &path)?;
    let lsp = state.lsp.clone();
    lsp.complete(&r, &p, version, text, line, character, trigger)
        .await
}

/// Definition, hover, rename or formatting for an open file.
#[tauri::command]
pub async fn lsp_query(
    state: State<'_, AppState>,
    directory: String,
    path: String,
    version: i64,
    text: String,
    query: hearth_lsp::Query,
) -> HearthResult<Value> {
    let r = root(&directory)?;
    let p = abs(&r, &path)?;
    let lsp = state.lsp.clone();
    lsp.query(&r, &p, version, text, query).await
}

#[tauri::command]
pub async fn lsp_resolve(
    state: State<'_, AppState>,
    directory: String,
    path: String,
    item: Value,
) -> HearthResult<Value> {
    let r = root(&directory)?;
    let p = abs(&r, &path)?;
    let lsp = state.lsp.clone();
    lsp.resolve(&r, &p, item).await
}

#[tauri::command]
pub async fn lsp_servers() -> HearthResult<Vec<ServerStatus>> {
    blocking(|| ServerId::ALL.iter().map(|id| servers::status(*id)).collect()).await
}

#[tauri::command]
pub async fn lsp_install(state: State<'_, AppState>, id: ServerId) -> HearthResult<ServerStatus> {
    blocking(move || servers::install(id)).await??;
    state.lsp.stop(Some(id));
    // jdtls loads Spring Tools' bundles at start.
    if id == ServerId::Spring {
        state.lsp.stop(Some(ServerId::Java));
    }
    blocking(move || servers::status(id)).await
}

#[tauri::command]
pub async fn lsp_uninstall(state: State<'_, AppState>, id: ServerId) -> HearthResult<ServerStatus> {
    state.lsp.stop(Some(id));
    if id == ServerId::Spring {
        state.lsp.stop(Some(ServerId::Java));
    }
    blocking(move || servers::uninstall(id)).await??;
    blocking(move || servers::status(id)).await
}

/// Restarts every running server (they start again with the next edit or completion).
#[tauri::command]
pub fn lsp_restart(state: State<'_, AppState>) {
    state.lsp.stop(None);
}

/// Spring Tools' index (beans, injection points, request mappings) of the project's source.
#[tauri::command]
pub async fn spring_index(state: State<'_, AppState>, directory: String) -> HearthResult<Vec<hearth_lsp::SpringProjectIndex>> {
    let d = root(&directory)?;
    state.lsp.spring_index(&d).await
}
