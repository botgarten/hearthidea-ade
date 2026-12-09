use super::{HearthResult, blocking, root};
use crate::state::AppState;
use hearth_search::index::{TextHit, TextQuery};
use serde::Serialize;
use std::collections::HashMap;
use tauri::{Manager, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// files | symbols | text
    scope: &'static str,
    title: String,
    subtitle: String,
    path: String,
    line: Option<usize>,
    kind: Option<String>,
    score: i32,
}

/// Search Everywhere (double ⇧): files and symbols, ranked like IntelliJ.
#[tauri::command]
pub async fn search_everywhere(state: State<'_, AppState>, directory: String, query: String, scope: String) -> HearthResult<Vec<Item>> {
    let d = root(&directory)?;
    let app = state.app.clone();
    blocking(move || {
        let s = app.state::<AppState>();
        let mut items = vec![];
        let q = query.trim();
        if scope == "all" || scope == "files" {
            for path in s.files(&d).iter() {
                let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
                let sc = hearth_search::score(name, q).map(|n| n + 200).or_else(|| hearth_search::score(path, q));
                if let Some(score) = sc {
                    items.push(Item { scope: "files", title: name.into(), subtitle: folder.into(), path: path.clone(), line: None, kind: None, score });
                }
            }
        }
        if (scope == "all" || scope == "symbols") && !q.is_empty() {
            for sym in s.symbols(&d).iter() {
                if let Some(score) = hearth_search::score(&sym.name, q) {
                    items.push(Item {
                        scope: "symbols",
                        title: sym.name.clone(),
                        subtitle: format!("{}:{}", sym.path, sym.line),
                        path: sym.path.clone(),
                        line: Some(sym.line),
                        kind: Some(sym.kind.clone()),
                        score: score + 50,
                    });
                }
            }
        }
        items.sort_by(|a, b| b.score.cmp(&a.score).then(a.title.len().cmp(&b.title.len())));
        items.truncate(if scope == "all" { 60 } else { 200 });
        items
    })
    .await
}

#[tauri::command]
pub async fn search_text(state: State<'_, AppState>, directory: String, query: TextQuery) -> HearthResult<Vec<TextHit>> {
    let d = root(&directory)?;
    let app = state.app.clone();
    blocking(move || {
        let files = app.state::<AppState>().files(&d);
        hearth_search::text_search(&d, &files, &query, 1000).map_err(hearth_core::HearthError::Invalid)
    })
    .await?
}

#[tauri::command]
pub async fn find_usages(
    state: State<'_, AppState>,
    directory: String,
    query: hearth_search::usages::UsageQuery,
    overrides: Option<HashMap<String, String>>,
) -> HearthResult<hearth_search::usages::UsageResult> {
    let d = root(&directory)?;
    let app = state.app.clone();
    blocking(move || {
        let files = app.state::<AppState>().files(&d);
        hearth_search::usages::find(&d, &files, &query, &overrides.unwrap_or_default())
    })
    .await
}

#[tauri::command]
pub async fn find_definition(
    state: State<'_, AppState>,
    directory: String,
    symbol: String,
    qualifier: Option<String>,
    current: Option<String>,
) -> HearthResult<Vec<hearth_search::symbols::SymbolLocation>> {
    let d = root(&directory)?;
    let app = state.app.clone();
    blocking(move || {
        let files = app.state::<AppState>().files(&d);
        hearth_search::symbols::find_definition(&d, &files, &symbol, qualifier.as_deref(), current.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn test_report(state: State<'_, AppState>, directory: String) -> HearthResult<hearth_search::reports::TestReport> {
    let d = root(&directory)?;
    let app = state.app.clone();
    blocking(move || {
        let files = app.state::<AppState>().files(&d);
        hearth_search::reports::scan(&d, &files)
    })
    .await
}

#[tauri::command]
pub async fn mermaid_scan(state: State<'_, AppState>, directory: String) -> HearthResult<Vec<hearth_search::mermaid::MermaidDiagram>> {
    let d = root(&directory)?;
    let app = state.app.clone();
    blocking(move || {
        let files = app.state::<AppState>().files(&d);
        hearth_search::mermaid::scan(&d, &files)
    })
    .await
}
