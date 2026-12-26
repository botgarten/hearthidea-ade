use super::{HearthError, HearthResult, blocking, root};
use crate::state::AppState;
use base64::Engine;
use hearth_agents::chat::ChatMeta;
use hearth_agents::host::ChatImage;
use hearth_agents::copilot_config::{self, Scope};
use hearth_agents::{ChatView, Purpose, RunView, hooks};
use hearth_sandbox::{AgentKind, LaunchOptions};
use tauri::State;

#[tauri::command]
pub fn agents_list(state: State<'_, AppState>) -> Vec<RunView> {
    state.agents.runs()
}

#[tauri::command]
pub async fn agent_kinds() -> HearthResult<Vec<hearth_sandbox::AgentInfo>> {
    blocking(|| AgentKind::ALL.iter().map(|k| k.info()).collect()).await
}

#[tauri::command]
pub async fn agent_start(
    state: State<'_, AppState>,
    kind: AgentKind,
    directory: String,
    options: Option<LaunchOptions>,
    resume_session: Option<String>,
    login: Option<bool>,
    chat: Option<bool>,
) -> HearthResult<String> {
    let dir = root(&directory)?;
    let agents = state.agents.clone();
    let purpose = if login == Some(true) { Purpose::Login } else { Purpose::Session };
    let chat = chat == Some(true);
    blocking(move || agents.start(kind, dir, purpose, options.unwrap_or_default(), resume_session, chat)).await?
}

#[tauri::command]
pub async fn agent_resume(state: State<'_, AppState>, id: String) -> HearthResult<()> {
    let agents = state.agents.clone();
    blocking(move || agents.resume(&id)).await
}

#[tauri::command]
pub fn agent_stop(state: State<'_, AppState>, id: String) {
    state.agents.stop(&id)
}

#[tauri::command]
pub fn agent_remove(state: State<'_, AppState>, id: String) {
    state.agents.remove(&id)
}

#[tauri::command]
pub fn agent_rename(state: State<'_, AppState>, id: String, title: String) {
    state.agents.rename(&id, &title)
}

#[tauri::command]
pub fn agent_acknowledge(state: State<'_, AppState>, id: String) {
    state.agents.acknowledge(&id)
}

/// Keyboard input from xterm.js (UTF-8 text or base64 for binary).
#[tauri::command]
pub fn agent_write(state: State<'_, AppState>, id: String, data: String, base64: Option<bool>) -> HearthResult<()> {
    let bytes = if base64 == Some(true) {
        base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| HearthError::invalid(e.to_string()))?
    } else {
        data.into_bytes()
    };
    state.agents.write(&id, &bytes);
    Ok(())
}

#[tauri::command]
pub fn agent_resize(state: State<'_, AppState>, id: String, cols: u16, rows: u16) {
    state.agents.resize(&id, cols.clamp(10, 1000), rows.clamp(4, 500))
}

#[tauri::command]
pub async fn agent_send_prompt(state: State<'_, AppState>, id: String, text: String) -> HearthResult<()> {
    let agents = state.agents.clone();
    blocking(move || agents.send_prompt(&id, &text)).await?
}

// ---------- Chat sessions (Agent Client Protocol, experimental) ----------

#[tauri::command]
pub fn agent_chat(state: State<'_, AppState>, id: String) -> HearthResult<ChatView> {
    state
        .agents
        .chat(&id)
        .ok_or_else(|| HearthError::not_found("Session not found"))
}

#[tauri::command]
pub async fn agent_chat_send(state: State<'_, AppState>, id: String, text: String, images: Option<Vec<ChatImage>>) -> HearthResult<()> {
    let agents = state.agents.clone();
    blocking(move || agents.chat_send(&id, &text, images.unwrap_or_default())).await?
}

#[tauri::command]
pub async fn agent_chat_cancel(state: State<'_, AppState>, id: String) -> HearthResult<()> {
    let agents = state.agents.clone();
    blocking(move || agents.chat_cancel(&id)).await?
}

#[tauri::command]
pub async fn agent_chat_permission(
    state: State<'_, AppState>,
    id: String,
    item: String,
    option: Option<String>,
) -> HearthResult<()> {
    let agents = state.agents.clone();
    blocking(move || agents.chat_permission(&id, &item, option)).await?
}

#[tauri::command]
pub async fn agent_chat_answer(
    state: State<'_, AppState>,
    id: String,
    item: String,
    action: String,
    content: Option<serde_json::Value>,
) -> HearthResult<()> {
    let agents = state.agents.clone();
    blocking(move || agents.chat_answer(&id, &item, &action, content)).await?
}

#[tauri::command]
pub async fn agent_chat_set_option(
    state: State<'_, AppState>,
    id: String,
    option: String,
    value: String,
) -> HearthResult<ChatMeta> {
    let agents = state.agents.clone();
    blocking(move || agents.chat_set_option(&id, &option, &value)).await?
}

#[tauri::command]
pub async fn agent_set_chat_mode(state: State<'_, AppState>, id: String, chat: bool) -> HearthResult<()> {
    let agents = state.agents.clone();
    blocking(move || agents.set_chat_mode(&id, chat)).await?
}

// ---------- GitHub Copilot CLI settings (`copilot config`, in the sandbox) ----------

#[tauri::command]
pub async fn copilot_config_list(directory: String, scope: Scope) -> HearthResult<serde_json::Value> {
    let dir = root(&directory)?;
    blocking(move || copilot_config::list(&dir, scope)).await?
}

#[tauri::command]
pub async fn copilot_config_help(directory: String) -> HearthResult<Vec<copilot_config::SettingHelp>> {
    let dir = root(&directory)?;
    blocking(move || copilot_config::help(&dir)).await?
}

#[tauri::command]
pub async fn copilot_config_set(
    directory: String,
    scope: Scope,
    key: String,
    value: String,
) -> HearthResult<()> {
    let dir = root(&directory)?;
    blocking(move || copilot_config::set(&dir, scope, &key, &value)).await?
}

#[tauri::command]
pub async fn copilot_config_remove(
    directory: String,
    scope: Scope,
    key: String,
    item: Option<String>,
) -> HearthResult<()> {
    let dir = root(&directory)?;
    blocking(move || copilot_config::remove(&dir, scope, &key, item.as_deref())).await?
}

#[tauri::command]
pub fn agent_scrollback(state: State<'_, AppState>, id: String) -> String {
    state.agents.scrollback(&id)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalView {
    nodes: Vec<hearth_agents::journal::JournalTree>,
    current: Option<String>,
}

#[tauri::command]
pub fn agent_journal(state: State<'_, AppState>, id: String) -> JournalView {
    JournalView { nodes: state.agents.journal(&id), current: state.agents.journal_current(&id) }
}

/// What agents are told about `hearth-journal` (sent again when a session records nothing).
#[tauri::command]
pub fn journal_instruction() -> &'static str {
    hearth_sandbox::journal_support::INSTRUCTION
}

#[tauri::command]
pub async fn agent_revoke(state: State<'_, AppState>, id: String, node: String, reason: String) -> HearthResult<()> {
    let agents = state.agents.clone();
    blocking(move || agents.revoke(&id, &node, &reason)).await?
}

#[tauri::command]
pub fn agent_set_dark(state: State<'_, AppState>, dark: bool) {
    state.agents.set_dark(dark)
}

#[tauri::command]
pub fn agent_set_journal(state: State<'_, AppState>, on: bool) {
    state.agents.set_journal_enabled(on)
}

#[tauri::command]
pub async fn terminal_open(state: State<'_, AppState>, directory: String, host: Option<bool>) -> HearthResult<String> {
    let dir = root(&directory)?;
    let agents = state.agents.clone();
    blocking(move || agents.open_terminal(&dir, host == Some(true))).await?
}

#[tauri::command]
pub fn terminal_close(state: State<'_, AppState>, id: String) {
    state.agents.close_terminal(&id)
}


#[tauri::command]
pub async fn hooks_load(directory: String) -> HearthResult<hooks::HookSet> {
    let dir = root(&directory)?;
    blocking(move || hooks::load(&dir)).await
}

#[tauri::command]
pub fn hook_templates() -> Vec<hooks::HookTemplate> {
    hooks::templates()
}

#[tauri::command]
pub async fn hook_create(directory: String, hook: hooks::NewHook) -> HearthResult<String> {
    let dir = root(&directory)?;
    blocking(move || hooks::create(&hook, &dir).map_err(HearthError::Invalid)).await?
}

#[tauri::command]
pub async fn hook_set_enabled(directory: String, file: String, index: usize, enabled: bool) -> HearthResult<()> {
    let dir = root(&directory)?;
    blocking(move || hooks::set_enabled(&file, index, enabled, &dir).map_err(HearthError::Invalid)).await?
}

#[tauri::command]
pub async fn hook_delete(directory: String, file: String, index: usize) -> HearthResult<()> {
    let dir = root(&directory)?;
    blocking(move || hooks::delete(&file, index, &dir).map_err(HearthError::Invalid)).await?
}

#[tauri::command]
pub async fn hook_run(state: State<'_, AppState>, directory: String, hook: String, run: Option<String>) -> HearthResult<()> {
    let dir = root(&directory)?;
    let agents = state.agents.clone();
    blocking(move || agents.run_hook(&dir, &hook, run.as_deref())).await?
}

#[tauri::command]
pub async fn hook_trust(state: State<'_, AppState>, directory: String, file: String) -> HearthResult<()> {
    let dir = root(&directory)?;
    let agents = state.agents.clone();
    blocking(move || agents.trust_hook_file(&dir, &file)).await?
}

#[tauri::command]
pub fn hook_activity(state: State<'_, AppState>) -> Vec<hearth_agents::host::HookActivity> {
    state.agents.hook_activity()
}
