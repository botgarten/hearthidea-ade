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
    debug: Option<bool>,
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
    // A free local port for the JVM's debug agent (Gradle picks its own: 5005).
    let debug_port = match debug {
        Some(true) => Some(std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port()),
        _ => None,
    };
    blocking(move || runner.start(&d, task, profile, port, debug_port)).await?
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

/// Maven tool window: the reactor tree read from the POMs.
#[tauri::command]
pub async fn maven_projects(directory: String) -> HearthResult<Vec<hearth_build::maven::MavenProject>> {
    let d = root(&directory)?;
    blocking(move || hearth_build::maven::projects(&d)).await
}

/// Runs a checked goal line (lifecycle phase, plugin goal or "Execute Maven Goal") in a Maven project.
#[tauri::command]
pub async fn maven_run(
    state: State<'_, AppState>,
    directory: String,
    project: String,
    goals: String,
    profiles: Vec<String>,
    offline: bool,
    skip_tests: bool,
) -> HearthResult<String> {
    let d = root(&directory)?;
    let d2 = d.clone();
    let task = blocking(move || hearth_build::maven::goal_task(&d2, &project, &goals, &profiles, offline, skip_tests))
        .await?
        .map_err(HearthError::invalid)?;
    let runner = state.build.clone();
    blocking(move || runner.start(&d, task, None, None, None)).await?
}
