//! Commands, one module per domain. Every command returns `Result<_, HearthError>`
//! (serialized as `{kind, message}`), heavy work runs off the main thread.

pub mod agents;
pub mod app;
pub mod build;
pub mod ci;
pub mod debug;
pub mod docker;
pub mod fs;
pub mod git;
pub mod lsp;
pub mod plugins;
pub mod search;
pub mod specs;

pub use hearth_core::{HearthError, HearthResult};

/// Runs blocking work on the blocking pool.
pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> HearthResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| HearthError::invalid(e.to_string()))
}

/// A project root the UI sent: must be an existing absolute folder.
pub fn root(path: &str) -> HearthResult<String> {
    if !hearth_core::paths::is_absolute_folder(path) || path.contains('\0') {
        return Err(HearthError::invalid("Invalid project folder."));
    }
    let r = hearth_core::paths::resolve(path);
    if !std::path::Path::new(&r).is_dir() {
        return Err(HearthError::NotFound(path.into()));
    }
    Ok(r)
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        app::app_info,
        app::check_update,
        app::sandbox_settings,
        app::save_sandbox_settings,
        app::export_settings,
        app::preview_settings_import,
        app::installed_jdks,
        app::default_jdk,
        app::sandbox_profile,
        app::credential_set,
        app::credential_delete,
        app::credential_exists,
        agents::agents_list,
        agents::agent_kinds,
        agents::agent_start,
        agents::agent_resume,
        agents::agent_stop,
        agents::agent_remove,
        agents::agent_rename,
        agents::agent_acknowledge,
        agents::agent_write,
        agents::agent_resize,
        agents::agent_send_prompt,
        agents::agent_chat,
        agents::agent_chat_send,
        agents::agent_chat_cancel,
        agents::agent_chat_permission,
        agents::agent_chat_answer,
        agents::agent_chat_set_option,
        agents::agent_set_chat_mode,
        agents::copilot_config_list,
        agents::copilot_config_help,
        agents::copilot_config_set,
        agents::copilot_config_remove,
        agents::agent_scrollback,
        agents::agent_journal,
        agents::agent_revoke,
        agents::journal_instruction,
        agents::agent_set_dark,
        agents::agent_set_journal,
        agents::terminal_open,
        agents::terminal_close,
        agents::hooks_load,
        agents::hook_templates,
        agents::hook_create,
        agents::hook_set_enabled,
        agents::hook_delete,
        agents::hook_run,
        agents::hook_trust,
        agents::hook_activity,
        fs::project_open,
        fs::fs_list,
        fs::fs_read,
        fs::fs_write,
        fs::fs_create,
        fs::fs_rename,
        fs::fs_trash,
        fs::fs_reveal,
        git::git_snapshot,
        git::git_diff,
        git::git_head_content,
        git::git_branches,
        git::git_checkout,
        git::git_create_branch,
        git::git_stage,
        git::git_unstage,
        git::git_stage_all,
        git::git_unstage_all,
        git::git_discard,
        git::git_ignore,
        git::git_show,
        git::git_log,
        git::git_stash_diff,
        git::git_blame,
        git::git_op,
        git::git_pull,
        git::git_clone,
        git::git_generate_message,
        ci::ci_remote,
        ci::ci_token_save,
        ci::ci_token_delete,
        ci::ci_pipelines,
        ci::ci_issues,
        ci::ci_close_issue,
        ci::ci_jobs,
        ci::ci_log,
        ci::ci_action,
        ci::ci_workflows,
        ci::cr_list,
        ci::cr_detail,
        ci::cr_files,
        ci::cr_comments,
        ci::cr_comment,
        ci::cr_reply,
        ci::cr_review,
        ci::cr_merge,
        ci::cr_create,
        build::build_scan,
        build::build_runs,
        build::build_start,
        build::spring_actuator,
        lsp::spring_index,
        build::build_stop,
        build::build_output,
        build::build_clear,
        build::maven_projects,
        build::maven_run,
        debug::debug_start,
        debug::debug_request,
        debug::debug_stop,
        docker::docker_engines,
        docker::docker_containers,
        docker::docker_action,
        docker::docker_logs,
        docker::docker_images,
        docker::docker_create,
        docker::docker_start_engine,
        docker::docker_create_lima,
        search::search_everywhere,
        search::search_text,
        search::find_usages,
        search::find_definition,
        search::test_report,
        search::mermaid_scan,
        specs::specs_list,
        specs::spec_create,
        specs::spec_approve,
        specs::spec_revoke,
        specs::spec_set_task,
        specs::spec_set_checks,
        specs::spec_set_guided,
        specs::spec_step_approve,
        specs::spec_step_revoke,
        specs::spec_next_iteration,
        specs::spec_prompt,
        specs::steering_list,
        lsp::lsp_change,
        lsp::lsp_saved,
        lsp::lsp_close,
        lsp::lsp_complete,
        lsp::lsp_resolve,
        lsp::lsp_servers,
        lsp::lsp_install,
        lsp::lsp_uninstall,
        lsp::lsp_restart,
        plugins::plugin_catalog,
        plugins::plugin_marketplace_add,
        plugins::plugin_marketplace_refresh,
        plugins::plugin_marketplace_remove,
        plugins::plugin_preview,
        plugins::plugin_preview_discard,
        plugins::plugin_install,
        plugins::plugin_set_agents,
        plugins::plugin_uninstall,
    ]
}
