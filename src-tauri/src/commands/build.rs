use super::{HearthError, HearthResult, blocking, root};
use crate::state::AppState;
use hearth_build::{BuildProject, BuildRunView, BuildTask};
use tauri::State;

#[tauri::command]
pub async fn build_scan(directory: String) -> HearthResult<Vec<BuildProject>> {
    let d = root(&directory)?;
    blocking(move || hearth_build::scan(&d)).await
}

#[tauri::command]
pub fn build_runs(state: State<'_, AppState>) -> Vec<BuildRunView> {
    state.build.runs()
}

/// The task must be one the detector found in this project (the UI can't invent commands).
#[tauri::command]
pub async fn build_start(
    state: State<'_, AppState>,
    directory: String,
    task_id: String,
    profile: Option<String>,
    port: Option<u16>,
) -> HearthResult<String> {
    let d = root(&directory)?;
    let d2 = d.clone();
    let task: BuildTask = blocking(move || hearth_build::scan(&d2))
        .await?
        .into_iter()
        .flat_map(|p| p.tasks)
        .find(|t| t.id == task_id)
        .ok_or_else(|| HearthError::not_found("This task no longer exists. Refresh the list."))?;
    let runner = state.build.clone();
    blocking(move || runner.start(&d, task, profile, port)).await?
}

#[tauri::command]
pub fn build_stop(state: State<'_, AppState>, id: String) {
    state.build.stop(&id)
}

#[tauri::command]
pub fn build_output(state: State<'_, AppState>, id: String) -> String {
    state.build.output(&id)
}

#[tauri::command]
pub fn build_clear(state: State<'_, AppState>, directory: String) -> HearthResult<()> {
    let d = root(&directory)?;
    state.build.clear_finished(&d);
    Ok(())
}
