use super::{HearthError, HearthResult, blocking, root};
use hearth_git::host::{self, Branch, BlameLine, Commit, OpResult, Snapshot};
use hearth_git::checkpoint::{self, Checkpoint, Restored};
use hearth_git::ops::{self, GitOperation};
use hearth_git::worktree;
use hearth_sandbox::worktrees::Worktree;

#[tauri::command]
pub async fn git_snapshot(directory: String) -> HearthResult<Snapshot> {
    let d = root(&directory)?;
    blocking(move || host::snapshot(&d)).await
}

#[tauri::command]
pub async fn git_diff(directory: String, path: String, untracked: bool, staged: bool) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || host::diff(&path, &d, untracked, staged)).await
}

#[tauri::command]
pub async fn git_head_content(directory: String, path: String) -> HearthResult<Option<String>> {
    let d = root(&directory)?;
    blocking(move || host::content_at_head(&path, &d)).await
}

#[tauri::command]
pub async fn git_branches(directory: String) -> HearthResult<Vec<Branch>> {
    let d = root(&directory)?;
    blocking(move || host::branches(&d)).await
}

fn result(r: OpResult) -> HearthResult<String> {
    if r.ok { Ok(r.output) } else { Err(HearthError::Git(r.output)) }
}

#[tauri::command]
pub async fn git_checkout(directory: String, name: String) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || {
        let b = host::branches(&d).into_iter().find(|b| b.name == name).ok_or_else(|| HearthError::not_found(name.clone()))?;
        result(host::checkout(&b, &d))
    })
    .await?
}

#[tauri::command]
pub async fn git_create_branch(directory: String, name: String) -> HearthResult<String> {
    let d = root(&directory)?;
    if !ops::valid_ref(&name) {
        return Err(HearthError::invalid("Invalid branch name."));
    }
    blocking(move || result(host::create_branch(&name, &d))).await?
}

#[tauri::command]
pub async fn git_stage(directory: String, paths: Vec<String>) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || result(host::stage(&paths, &d))).await?
}

#[tauri::command]
pub async fn git_unstage(directory: String, paths: Vec<String>) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || result(host::unstage(&paths, &d))).await?
}

#[tauri::command]
pub async fn git_stage_all(directory: String) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || result(host::stage_all(&d))).await?
}

#[tauri::command]
pub async fn git_unstage_all(directory: String) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || result(host::unstage_all(&d))).await?
}

#[tauri::command]
pub async fn git_discard(directory: String, paths: Vec<String>, untracked: Vec<String>) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || result(host::discard(&paths, &untracked, &d))).await?
}

#[tauri::command]
pub async fn git_ignore(directory: String, patterns: Vec<String>) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || host::add_to_gitignore(&patterns, &d).map_err(HearthError::Git)).await?
}

#[tauri::command]
pub async fn git_show(directory: String, commit: String) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || host::show(&commit, &d)).await
}

#[tauri::command]
pub async fn git_log(directory: String, r#ref: Option<String>, limit: Option<u32>) -> HearthResult<Vec<Commit>> {
    let d = root(&directory)?;
    blocking(move || host::log(r#ref.as_deref().unwrap_or("--all"), limit.unwrap_or(300).min(2000), &d)).await
}

#[tauri::command]
pub async fn git_stash_diff(directory: String, index: u32) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || host::stash_diff(index, &d)).await
}

#[tauri::command]
pub async fn git_blame(directory: String, path: String) -> HearthResult<Vec<BlameLine>> {
    let d = root(&directory)?;
    blocking(move || host::blame(&path, &d)).await
}

/// Commit, merge, stash, fetch, push … (sandboxed when the sandbox is on).
#[tauri::command]
pub async fn git_op(directory: String, op: GitOperation) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || result(ops::run(&op, &d))).await?
}

#[tauri::command]
pub async fn git_pull(directory: String) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || result(ops::pull(&d))).await?
}

#[tauri::command]
pub async fn git_clone(url: String, destination: String) -> HearthResult<String> {
    if !ops::valid_clone_url(&url) {
        return Err(HearthError::invalid("Unsupported repository URL."));
    }
    let parent = std::path::Path::new(&destination).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    root(&parent)?;
    blocking(move || result(ops::clone(&url, &destination))).await?
}

#[tauri::command]
pub async fn git_generate_message(directory: String, kind: hearth_sandbox::AgentKind) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || {
        let snap = host::snapshot(&d);
        hearth_git::commit_message::generate(kind, &d, &snap.changes)
    })
    .await?
}

// ---------- Checkpoints (the project's files before each agent turn) ----------

#[tauri::command]
pub async fn checkpoint_list(directory: String) -> HearthResult<Vec<Checkpoint>> {
    let d = root(&directory)?;
    blocking(move || checkpoint::list(&d).map_err(HearthError::Git)).await?
}

#[tauri::command]
pub async fn checkpoint_diff(directory: String, id: String) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || checkpoint::diff(&d, &id).map_err(HearthError::Git)).await?
}

#[tauri::command]
pub async fn checkpoint_restore(directory: String, id: String) -> HearthResult<Restored> {
    let d = root(&directory)?;
    blocking(move || checkpoint::restore(&d, &id).map_err(HearthError::Git)).await?
}

// ---------- Worktrees (one folder and branch per agent) ----------

#[tauri::command]
pub async fn worktree_list(directory: String) -> HearthResult<Vec<Worktree>> {
    let d = root(&directory)?;
    blocking(move || worktree::list(&d)).await
}

/// Creates a branch with its own worktree; returns the folder to open.
#[tauri::command]
pub async fn worktree_create(directory: String, branch: String) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || worktree::create(&d, &branch).map_err(HearthError::Git)).await?
}

#[tauri::command]
pub async fn worktree_remove(path: String, force: bool) -> HearthResult<()> {
    let p = root(&path)?;
    blocking(move || worktree::remove(&p, force).map_err(HearthError::Git)).await?
}
