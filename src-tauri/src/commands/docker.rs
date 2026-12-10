//! Services tool window: container engines and their containers.
use super::{HearthResult, blocking};
use hearth_docker::{Action, Container, CreateSpec, Engine};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Engines {
    engines: Vec<Engine>,
    lima_installed: bool,
}

#[tauri::command]
pub async fn docker_engines(fresh: bool) -> HearthResult<Engines> {
    blocking(move || Engines {
        engines: hearth_docker::engines(fresh),
        lima_installed: hearth_docker::lima_installed(),
    })
    .await
}

#[tauri::command]
pub async fn docker_containers(engine: String) -> HearthResult<Vec<Container>> {
    blocking(move || hearth_docker::containers(&engine)).await?
}

#[tauri::command]
pub async fn docker_action(engine: String, id: String, action: Action) -> HearthResult<()> {
    blocking(move || hearth_docker::action(&engine, &id, action)).await?
}

#[tauri::command]
pub async fn docker_logs(engine: String, id: String, tail: u32) -> HearthResult<String> {
    blocking(move || hearth_docker::logs(&engine, &id, tail)).await?
}

#[tauri::command]
pub async fn docker_images(engine: String) -> HearthResult<Vec<String>> {
    blocking(move || hearth_docker::images(&engine)).await?
}

#[tauri::command]
pub async fn docker_create(engine: String, spec: CreateSpec) -> HearthResult<String> {
    blocking(move || hearth_docker::create(&engine, &spec)).await?
}

#[tauri::command]
pub async fn docker_start_engine(engine: String) -> HearthResult<()> {
    blocking(move || hearth_docker::start_engine(&engine)).await?
}

#[tauri::command]
pub async fn docker_create_lima(name: String) -> HearthResult<()> {
    blocking(move || hearth_docker::create_lima_docker(&name)).await?
}
