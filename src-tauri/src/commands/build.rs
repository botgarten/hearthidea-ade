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

/// What `spring_actuator` found: the endpoint's JSON, or why there is none.
#[derive(serde::Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum ActuatorReply {
    Ok { data: serde_json::Value, url: String },
    /// Nothing answers on the port (app not started or still starting).
    NotRunning { url: String },
    /// The app runs but doesn't serve this endpoint (no Actuator, or not exposed).
    Missing { url: String, actuator: bool, code: u16 },
}

/// Reads one Actuator endpoint of a running Spring Boot app on this machine (Spring view).
#[tauri::command]
pub async fn spring_actuator(directory: String, project: String, port: u16, endpoint: String) -> HearthResult<ActuatorReply> {
    if !hearth_build::detector::ACTUATOR_ENDPOINTS.contains(&endpoint.as_str()) {
        return Err(HearthError::invalid("Unknown Actuator endpoint."));
    }
    if project.contains("..") || hearth_core::paths::looks_absolute(&project) {
        return Err(HearthError::invalid("Invalid project path."));
    }
    let dir = std::path::Path::new(&root(&directory)?).join(&project);
    let (dir2, dir3) = (dir.clone(), dir.clone());
    let (mgmt, base) = blocking(move || hearth_build::detector::actuator_location(&dir2)).await?;
    let url = format!("http://127.0.0.1:{}{base}/{endpoint}", mgmt.unwrap_or(port));
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| HearthError::Network(e.to_string()))?;
    let res = match client.get(&url).header("Accept", "application/json").send().await {
        Ok(r) => r,
        Err(e) if e.is_connect() || e.is_timeout() => return Ok(ActuatorReply::NotRunning { url }),
        Err(e) => return Err(HearthError::Network(e.to_string())),
    };
    let code = res.status().as_u16();
    // Health answers 503 with a body when something is DOWN.
    if !res.status().is_success() && !(endpoint == "health" && code == 503) {
        let actuator = blocking(move || hearth_build::detector::has_actuator(&dir3)).await?;
        return Ok(ActuatorReply::Missing { url, actuator, code });
    }
    let bytes = res.bytes().await.map_err(|e| HearthError::Network(e.to_string()))?;
    if bytes.len() > 32 << 20 {
        return Err(HearthError::invalid("The Actuator answer is too large."));
    }
    match serde_json::from_slice(&bytes) {
        Ok(data) => Ok(ActuatorReply::Ok { data, url }),
        Err(_) => {
            let actuator = blocking(move || hearth_build::detector::has_actuator(&dir3)).await?;
            Ok(ActuatorReply::Missing { url, actuator, code })
        }
    }
}
