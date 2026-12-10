use hearth_agents::AgentHost;
use hearth_build::BuildRunner;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

pub struct AppState {
    pub agents: Arc<AgentHost>,
    pub build: Arc<BuildRunner>,
    pub lsp: Arc<hearth_lsp::Lsp>,
    pub debug: Arc<hearth_debug::Debugger>,
    pub app: tauri::AppHandle,
    /// root → (built, files); rebuilt when stale or after file events.
    pub index: Mutex<HashMap<String, (Instant, Arc<Vec<String>>)>>,
    pub symbols: Mutex<HashMap<String, (Instant, Arc<Vec<hearth_search::symbols::Symbol>>)>>,
    pub watchers: Mutex<HashMap<String, crate::watch::Watch>>,
}

impl AppState {
    pub fn new(agents: Arc<AgentHost>, build: Arc<BuildRunner>, lsp: Arc<hearth_lsp::Lsp>, debug: Arc<hearth_debug::Debugger>, app: tauri::AppHandle) -> Self {
        Self {
            agents,
            build,
            lsp,
            debug,
            app,
            index: Mutex::new(HashMap::new()),
            symbols: Mutex::new(HashMap::new()),
            watchers: Mutex::new(HashMap::new()),
        }
    }

    pub fn files(&self, root: &str) -> Arc<Vec<String>> {
        if let Some((t, f)) = self.index.lock().get(root) {
            if t.elapsed().as_secs() < 60 {
                return f.clone();
            }
        }
        let files = Arc::new(hearth_search::index_files(root, 50_000));
        self.index.lock().insert(root.into(), (Instant::now(), files.clone()));
        files
    }

    pub fn symbols(&self, root: &str) -> Arc<Vec<hearth_search::symbols::Symbol>> {
        if let Some((t, s)) = self.symbols.lock().get(root) {
            if t.elapsed().as_secs() < 120 {
                return s.clone();
            }
        }
        let files = self.files(root);
        let s = Arc::new(hearth_search::symbols::index_symbols(root, &files, 30_000));
        self.symbols.lock().insert(root.into(), (Instant::now(), s.clone()));
        s
    }

    pub fn invalidate(&self, root: &str) {
        self.index.lock().remove(root);
        self.symbols.lock().remove(root);
    }
}
