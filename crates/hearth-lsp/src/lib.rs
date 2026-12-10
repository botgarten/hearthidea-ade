//! Language servers for the editor (code completion). One server per project and language,
//! started when the first file of that language opens, stopped with the app.

pub mod client;
pub mod servers;

use client::Client;
use hearth_core::{HearthError, HearthResult};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{Value, json};
pub use servers::{ServerId, ServerStatus};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::OnceCell;

/// Server state changes, for the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspEvent {
    pub root: String,
    pub server: ServerId,
    /// starting | ready | missing | error
    pub state: &'static str,
    pub message: Option<String>,
}

type Slot = Arc<OnceCell<Result<Arc<Client>, String>>>;

pub struct Lsp {
    servers: Mutex<HashMap<(String, ServerId), Slot>>,
    sink: Box<dyn Fn(LspEvent) + Send + Sync>,
}

/// Completion results, normalized from `CompletionItem[]` or `CompletionList`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Completions {
    pub is_incomplete: bool,
    pub items: Vec<Value>,
}

const MAX_ITEMS: usize = 3000;
const START_TIMEOUT: Duration = Duration::from_secs(120);

pub fn file_uri(path: &str) -> String {
    url::Url::from_file_path(path)
        .map(|u| u.to_string())
        .unwrap_or_else(|_| format!("file://{path}"))
}

/// Settings a server pulls with `workspace/configuration` (and gets pushed after start).
fn settings(id: ServerId) -> Value {
    match id {
        ServerId::Yaml => json!({
            "yaml": {
                "completion": true,
                "hover": true,
                "validate": true,
                "format": {"enable": true},
                "keyOrdering": false,
                "schemaStore": {"enable": true, "url": "https://www.schemastore.org/api/json/catalog.json"},
            },
            "redhat": {"telemetry": {"enabled": false}},
        }),
        ServerId::Java => {
            json!({"java": {"completion": {"maxResults": 500, "importOrder": ["java", "javax", "org", "com"]}}})
        }
        _ => json!({}),
    }
}

fn init_params(root: &str, id: ServerId) -> Value {
    let uri = file_uri(root);
    let name = root.rsplit('/').next().unwrap_or(root);
    let init_options = match id {
        ServerId::Typescript => {
            // The project's own TypeScript wins; ours (installed with the server) is the fallback.
            let ours = servers::install_dir(id).join("node_modules/typescript/lib");
            let mut o = json!({"preferences": {"includeCompletionsForModuleExports": true, "includeCompletionsWithInsertText": true}});
            if ours.is_dir() {
                o["tsserver"] = json!({"fallbackPath": ours.to_string_lossy()});
            }
            o
        }
        ServerId::Java => {
            // java-debug only loads at start: installing it restarts jdtls.
            let bundles: Vec<String> = servers::java_debug_jar().map(|p| p.to_string_lossy().into_owned()).into_iter().collect();
            json!({"settings": settings(id), "bundles": bundles})
        }
        _ => Value::Null,
    };
    json!({
        "processId": std::process::id(),
        "clientInfo": {"name": "HearthIDEA", "version": env!("CARGO_PKG_VERSION")},
        "rootUri": uri,
        "rootPath": root,
        "workspaceFolders": [{"uri": uri, "name": name}],
        "initializationOptions": init_options,
        "capabilities": {
            "general": {"positionEncodings": ["utf-16"]},
            "workspace": {"configuration": true, "workspaceFolders": true, "applyEdit": false},
            "window": {"workDoneProgress": false},
            "textDocument": {
                "synchronization": {"didSave": true, "willSave": false, "dynamicRegistration": false},
                "completion": {
                    "contextSupport": true,
                    "completionItem": {
                        "snippetSupport": true,
                        "documentationFormat": ["markdown", "plaintext"],
                        "deprecatedSupport": true,
                        "labelDetailsSupport": true,
                        "insertReplaceSupport": false,
                        "resolveSupport": {"properties": ["documentation", "detail", "additionalTextEdits"]},
                    },
                    "completionItemKind": {"valueSet": (1..=25).collect::<Vec<_>>()},
                },
            },
        },
    })
}

impl Lsp {
    pub fn new(sink: impl Fn(LspEvent) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            servers: Mutex::new(HashMap::new()),
            sink: Box::new(sink),
        })
    }

    fn emit(&self, root: &str, server: ServerId, state: &'static str, message: Option<String>) {
        (self.sink)(LspEvent {
            root: root.into(),
            server,
            state,
            message,
        });
    }

    /// The running server for a project, started on first use (concurrent callers share the start).
    async fn client(&self, root: &str, id: ServerId) -> HearthResult<Arc<Client>> {
        let slot = {
            let mut m = self.servers.lock();
            let key = (root.to_string(), id);
            let stale = m
                .get(&key)
                .and_then(|s| s.get())
                .is_some_and(|r| r.as_ref().is_ok_and(|c| !c.is_alive()));
            if stale {
                m.remove(&key);
            }
            m.entry(key).or_default().clone()
        };
        let r = slot.get_or_init(|| self.start(root, id)).await;
        r.clone().map_err(HearthError::invalid)
    }

    async fn start(&self, root: &str, id: ServerId) -> Result<Arc<Client>, String> {
        let spec = match servers::launch(id, root) {
            Ok(s) => s,
            Err(e) => {
                let missing = matches!(e, HearthError::NotFound(_));
                self.emit(
                    root,
                    id,
                    if missing { "missing" } else { "error" },
                    Some(e.to_string()),
                );
                return Err(e.to_string());
            }
        };
        self.emit(root, id, "starting", None);
        let result = async {
            let c = Client::spawn(&spec, root, file_uri(root))?;
            let init = c
                .request("initialize", init_params(root, id), START_TIMEOUT)
                .await;
            let init = match init {
                Ok(v) => v,
                Err(e) => {
                    c.kill();
                    return Err(e);
                }
            };
            *c.capabilities.lock() = init.get("capabilities").cloned().unwrap_or(Value::Null);
            *c.settings.lock() = settings(id);
            c.notify("initialized", json!({}))?;
            c.notify(
                "workspace/didChangeConfiguration",
                json!({"settings": settings(id)}),
            )?;
            HearthResult::Ok(c)
        }
        .await;
        match result {
            Ok(c) => {
                self.emit(root, id, "ready", None);
                Ok(c)
            }
            Err(e) => {
                self.emit(root, id, "error", Some(e.to_string()));
                Err(e.to_string())
            }
        }
    }

    /// Brings the server's copy of a document up to `version`.
    fn sync(c: &Client, path: &str, language: &str, version: i64, text: Option<&str>) -> HearthResult<()> {
        let uri = file_uri(path);
        let mut docs = c.docs.lock();
        match (docs.get(&uri).copied(), text) {
            (None, Some(text)) => {
                c.notify("textDocument/didOpen", json!({"textDocument": {"uri": uri, "languageId": language, "version": version, "text": text}}))?;
                docs.insert(uri, version);
            }
            (Some(v), Some(text)) if version > v => {
                c.notify("textDocument/didChange", json!({"textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": text}]}))?;
                docs.insert(uri, version);
            }
            _ => {}
        }
        Ok(())
    }

    fn server_for(path: &str) -> HearthResult<(ServerId, &'static str)> {
        ServerId::for_path(path).ok_or_else(|| HearthError::invalid("No language server for this file type."))
    }

    /// The editor opened (or changed) a file: start the server if needed and sync the text.
    /// `path` is absolute.
    pub async fn change(&self, root: &str, path: &str, version: i64, text: String) {
        let Ok((id, language)) = Self::server_for(path) else {
            return;
        };
        if let Ok(c) = self.client(root, id).await {
            let _ = Self::sync(&c, path, language, version, Some(&text));
        }
    }

    pub fn saved(&self, root: &str, path: &str) {
        self.with_open(root, path, |c, uri| {
            c.notify("textDocument/didSave", json!({"textDocument": {"uri": uri}}))
        });
    }

    pub fn close(&self, root: &str, path: &str) {
        self.with_open(root, path, |c, uri| {
            c.docs.lock().remove(uri);
            c.notify("textDocument/didClose", json!({"textDocument": {"uri": uri}}))
        });
    }

    fn with_open(&self, root: &str, path: &str, f: impl FnOnce(&Client, &str) -> HearthResult<()>) {
        let Ok((id, _)) = Self::server_for(path) else {
            return;
        };
        let slot = self.servers.lock().get(&(root.to_string(), id)).cloned();
        if let Some(Some(Ok(c))) = slot.as_ref().map(|s| s.get()) {
            let uri = file_uri(path);
            if c.docs.lock().contains_key(&uri) {
                let _ = f(c, &uri);
            }
        }
    }

    /// Completions at a position (`line`/`character` zero-based, UTF-16).
    #[allow(clippy::too_many_arguments)]
    pub async fn complete(
        &self,
        root: &str,
        path: &str,
        version: i64,
        text: String,
        line: u32,
        character: u32,
        trigger: Option<String>,
    ) -> HearthResult<Completions> {
        let (id, language) = Self::server_for(path)?;
        let c = self.client(root, id).await?;
        Self::sync(&c, path, language, version, Some(&text))?;
        let triggers: Vec<String> = c.capabilities.lock()["completionProvider"]["triggerCharacters"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        let context = match trigger {
            Some(ch) if triggers.contains(&ch) => json!({"triggerKind": 2, "triggerCharacter": ch}),
            _ => json!({"triggerKind": 1}),
        };
        let params = json!({"textDocument": {"uri": file_uri(path)}, "position": {"line": line, "character": character}, "context": context});
        let r = c
            .request("textDocument/completion", params, Duration::from_secs(15))
            .await?;
        let (is_incomplete, mut items) = match r {
            Value::Array(items) => (false, items),
            Value::Object(mut o) => (
                o.get("isIncomplete").and_then(Value::as_bool).unwrap_or(false),
                match o.remove("items") {
                    Some(Value::Array(a)) => a,
                    _ => vec![],
                },
            ),
            _ => (false, vec![]),
        };
        let truncated = items.len() > MAX_ITEMS;
        if truncated {
            items.sort_by(|a, b| {
                let k = |v: &Value| {
                    v.get("sortText")
                        .or(v.get("label"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string()
                };
                k(a).cmp(&k(b))
            });
            items.truncate(MAX_ITEMS);
        }
        Ok(Completions {
            is_incomplete: is_incomplete || truncated,
            items,
        })
    }

    /// Details of a completion item (documentation, auto-import edits), when the server offers them.
    pub async fn resolve(&self, root: &str, path: &str, item: Value) -> HearthResult<Value> {
        let (id, _) = Self::server_for(path)?;
        let c = self.client(root, id).await?;
        let can = c.capabilities.lock()["completionProvider"]["resolveProvider"]
            .as_bool()
            .unwrap_or(false);
        if !can {
            return Ok(item);
        }
        c.request("completionItem/resolve", item, Duration::from_secs(5))
            .await
    }

    /// Starts java-debug's adapter inside jdtls and returns its local TCP port. Installs
    /// java-debug first (and restarts jdtls) when it is missing.
    pub async fn start_java_debug(&self, root: &str) -> HearthResult<u16> {
        if servers::java_debug_jar().is_none() {
            tokio::task::spawn_blocking(servers::install_java_debug)
                .await
                .map_err(|e| HearthError::invalid(e.to_string()))??;
            self.stop(Some(ServerId::Java));
        }
        let c = self.client(root, ServerId::Java).await?;
        let r = c
            .request(
                "workspace/executeCommand",
                json!({"command": "vscode.java.startDebugSession", "arguments": []}),
                START_TIMEOUT,
            )
            .await?;
        r.as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .ok_or_else(|| HearthError::invalid("The Java language server has no debugger (java-debug didn't load)."))
    }

    /// Stops the servers of one kind (after installing or removing it), or all.
    pub fn stop(&self, only: Option<ServerId>) {
        let slots: Vec<Slot> = {
            let mut m = self.servers.lock();
            let keys: Vec<_> = m
                .keys()
                .filter(|(_, id)| only.is_none_or(|o| o == *id))
                .cloned()
                .collect();
            keys.into_iter().filter_map(|k| m.remove(&k)).collect()
        };
        for s in slots {
            if let Some(Ok(c)) = s.get() {
                c.shutdown();
            }
        }
    }

    /// Stops every server synchronously (app exit).
    pub fn kill_all(&self) {
        for (_, s) in self.servers.lock().drain() {
            if let Some(Ok(c)) = s.get() {
                c.kill();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uris_are_percent_encoded() {
        assert_eq!(file_uri("/Users/a b/x.java"), "file:///Users/a%20b/x.java");
    }

    #[test]
    fn init_asks_for_snippets_and_resolve() {
        let p = init_params("/p", ServerId::Rust);
        assert_eq!(p["rootUri"], "file:///p");
        assert_eq!(
            p["capabilities"]["textDocument"]["completion"]["completionItem"]["snippetSupport"],
            true
        );
    }
}
