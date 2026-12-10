//! Debugger (`hearth-debug`): Java via java-debug inside jdtls, attached to a JDWP port.

use super::{HearthResult, blocking, root};
use crate::state::AppState;
use hearth_core::HearthError;
use hearth_debug::FileBreakpoints;
use serde_json::Value;
use std::time::{Duration, Instant};
use tauri::State;

/// The JVM's debug agent prints this once it accepts a debugger.
const JDWP_READY: &str = "Listening for transport dt_socket at address:";

/// Attaches the debugger to a JVM: either a debug run of a build task (`run`, waits until its
/// agent listens) or any JVM listening on `port` (Attach to Process). Breakpoint paths are
/// absolute. Returns the session id.
#[tauri::command]
pub async fn debug_start(
    state: State<'_, AppState>,
    directory: String,
    run: Option<String>,
    port: Option<u16>,
    project: Option<String>,
    breakpoints: Vec<FileBreakpoints>,
) -> HearthResult<String> {
    let r = root(&directory)?;
    let jdwp = match &run {
        Some(id) => {
            let runner = state.build.clone();
            let id = id.clone();
            blocking(move || -> HearthResult<u16> {
                let started = Instant::now();
                loop {
                    let view = runner.runs().into_iter().find(|v| v.id == id).ok_or_else(|| HearthError::not_found("The run is gone."))?;
                    let port = view.debug_port.ok_or_else(|| HearthError::invalid("This run was not started for debugging."))?;
                    if runner.output(&id).contains(JDWP_READY) {
                        return Ok(port);
                    }
                    if view.state != hearth_build::RunState::Running {
                        return Err(HearthError::invalid("The program ended before the debugger could attach."));
                    }
                    if started.elapsed() > Duration::from_secs(600) {
                        return Err(HearthError::invalid("The program's debug agent didn't start within 10 minutes."));
                    }
                    std::thread::sleep(Duration::from_millis(300));
                }
            })
            .await??
        }
        None => port.ok_or_else(|| HearthError::invalid("Choose a run or a port to attach to."))?,
    };
    let dap = state.lsp.start_java_debug(&r).await?;
    let debugger = state.debug.clone();
    blocking(move || debugger.attach_java(dap, jdwp, project, breakpoints)).await?
}

#[tauri::command]
pub async fn debug_request(state: State<'_, AppState>, session: String, command: String, arguments: Value) -> HearthResult<Value> {
    let debugger = state.debug.clone();
    blocking(move || debugger.request(&session, &command, arguments)).await?
}

#[tauri::command]
pub async fn debug_stop(state: State<'_, AppState>, session: String) -> HearthResult<()> {
    let debugger = state.debug.clone();
    blocking(move || debugger.stop(&session)).await
}
