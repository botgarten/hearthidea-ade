use super::{HearthError, HearthResult, blocking, root};
use hearth_ci::*;
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteInfo {
    provider: CIProvider,
    origin: String,
    path: String,
    web_url: String,
    pipelines_page: String,
    read_token_page: String,
    write_token_page: String,
    has_read_token: bool,
    has_write_token: bool,
}

async fn remote(directory: &str) -> HearthResult<CIRemote> {
    let d = root(directory)?;
    blocking(move || CIRemote::of_repo(&d)).await?.ok_or_else(|| HearthError::not_found("This repository has no GitLab or GitHub remote."))
}

#[tauri::command]
pub async fn ci_remote(directory: String) -> HearthResult<Option<RemoteInfo>> {
    let Ok(r) = remote(&directory).await else { return Ok(None) };
    let o = r.origin.clone();
    let (read, write) = blocking(move || (token::load(&o, false).is_some(), token::load(&o, true).is_some())).await?;
    Ok(Some(RemoteInfo {
        provider: r.provider(),
        origin: r.origin.value().to_string(),
        path: r.path.clone(),
        web_url: r.web_url(),
        pipelines_page: r.pipelines_page(),
        read_token_page: r.token_page(false),
        write_token_page: r.token_page(true),
        has_read_token: read,
        has_write_token: write,
    }))
}

#[tauri::command]
pub async fn ci_token_save(directory: String, writing: bool, token: String) -> HearthResult<()> {
    let r = remote(&directory).await?;
    if token.trim().is_empty() || token.len() > 512 || token.chars().any(char::is_control) {
        return Err(HearthError::invalid("That doesn't look like a token."));
    }
    let ok = blocking(move || token::save(&r.origin, writing, &token)).await?;
    if ok { Ok(()) } else { Err(HearthError::invalid("The keychain refused the token.")) }
}

#[tauri::command]
pub async fn ci_token_delete(directory: String, writing: bool) -> HearthResult<()> {
    let r = remote(&directory).await?;
    blocking(move || token::delete(&r.origin, writing)).await
}

async fn client(directory: &str, writing: bool) -> HearthResult<Client> {
    let r = remote(directory).await?;
    blocking(move || Client::for_remote(&r, writing)).await?
}

#[tauri::command]
pub async fn ci_issues(directory: String) -> HearthResult<Vec<Issue>> {
    client(&directory, false).await?.issues().await
}

#[tauri::command]
pub async fn ci_close_issue(directory: String, number: u64, comment: String) -> HearthResult<()> {
    client(&directory, true).await?.close_issue(number, &comment).await
}

#[tauri::command]
pub async fn ci_pipelines(directory: String, r#ref: Option<String>) -> HearthResult<Vec<Pipeline>> {
    client(&directory, false).await?.pipelines(r#ref.as_deref()).await
}

#[tauri::command]
pub async fn ci_jobs(directory: String, pipeline: u64) -> HearthResult<Vec<Job>> {
    client(&directory, false).await?.jobs(pipeline).await
}

#[tauri::command]
pub async fn ci_log(directory: String, job: u64) -> HearthResult<String> {
    client(&directory, false).await?.log(job).await
}

#[tauri::command]
pub async fn ci_action(directory: String, action: PipelineAction) -> HearthResult<()> {
    client(&directory, true).await?.action(action).await
}

#[tauri::command]
pub async fn ci_workflows(directory: String) -> HearthResult<Vec<Workflow>> {
    client(&directory, false).await?.workflows().await
}

#[tauri::command]
pub async fn cr_list(directory: String, state: CRState) -> HearthResult<Vec<CRSummary>> {
    client(&directory, false).await?.change_requests(state).await
}

#[tauri::command]
pub async fn cr_detail(directory: String, number: u64) -> HearthResult<CRDetail> {
    client(&directory, false).await?.change_request(number).await
}

#[tauri::command]
pub async fn cr_files(directory: String, number: u64) -> HearthResult<Vec<CRFile>> {
    client(&directory, false).await?.change_request_files(number).await
}

#[tauri::command]
pub async fn cr_comments(directory: String, number: u64) -> HearthResult<Vec<CRComment>> {
    client(&directory, false).await?.change_request_comments(number).await
}

#[tauri::command]
pub async fn cr_comment(directory: String, number: u64, body: String, anchor: Option<LineAnchor>, refs: DiffRefs) -> HearthResult<()> {
    client(&directory, true).await?.add_comment(number, &body, anchor.as_ref(), &refs).await
}

#[tauri::command]
pub async fn cr_reply(directory: String, number: u64, thread: String, body: String) -> HearthResult<()> {
    client(&directory, true).await?.reply(number, &thread, &body).await
}

#[tauri::command]
pub async fn cr_review(directory: String, number: u64, verdict: Verdict, body: String) -> HearthResult<()> {
    client(&directory, true).await?.review(number, verdict, &body).await
}

#[tauri::command]
pub async fn cr_merge(directory: String, number: u64, options: MergeOptions, sha: String) -> HearthResult<()> {
    client(&directory, true).await?.merge(number, &options, &sha).await
}

#[tauri::command]
pub async fn cr_create(directory: String, request: NewChangeRequest) -> HearthResult<String> {
    client(&directory, true).await?.create_change_request(&request).await
}
