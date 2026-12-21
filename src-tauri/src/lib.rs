//! Tauri glue: state, events and commands. Domain logic lives in `crates/hearth-*`.

mod commands;
mod menu;
mod state;
mod watch;

use state::AppState;
use tauri::{Emitter, Manager};

struct Sink(tauri::AppHandle);

impl hearth_agents::EventSink for Sink {
    fn emit(&self, event: hearth_agents::HostEvent) {
        let _ = self.0.emit("host", event);
    }
}

pub fn run() {
    // Windows: grants a crashed run left on project folders go first.
    if cfg!(windows) {
        std::thread::spawn(hearth_sandbox::windows::recover);
    }
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init());
    // The native menu bar is macOS's; on Windows the title bar's gear holds the same menu.
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::build);
    builder
        .on_menu_event(|app, event| menu::forward(app, event.id().as_ref()))
        .setup(|app| {
            let handle = app.handle().clone();
            let agents = hearth_agents::AgentHost::new(std::sync::Arc::new(Sink(handle.clone())));
            let h2 = handle.clone();
            let build = hearth_build::BuildRunner::new(move |e| {
                let _ = h2.emit("build", e);
            });
            let h3 = handle.clone();
            let lsp = hearth_lsp::Lsp::new(move |e| {
                let _ = h3.emit("lsp", e);
            });
            let h4 = handle.clone();
            let debug = hearth_debug::Debugger::new(move |e| {
                let _ = h4.emit("debug", e);
            });
            app.manage(AppState::new(agents.clone(), build, lsp, debug, handle.clone()));
            agents.restart_running();
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                if let Some(s) = window.try_state::<AppState>() {
                    s.debug.stop_all();
                    s.build.stop_all();
                    s.lsp.kill_all();
                    s.agents.save();
                }
                // Windows: a closed ConPTY does not end its processes. Sessions stop with the app
                // (they were saved above and resume next time), then every grant goes.
                if cfg!(windows) {
                    if let Some(s) = window.try_state::<AppState>() {
                        s.agents.stop_all();
                    }
                    hearth_sandbox::windows::release_all();
                }
            }
        })
        .invoke_handler(commands::handler())
        .run(tauri::generate_context!())
        .expect("error while running HIDE");
}
