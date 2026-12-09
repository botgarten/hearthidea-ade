//! Project file watcher: tells the UI which paths changed (project tree, open editors, Git).

use notify::{RecursiveMode, Watcher};
use std::sync::mpsc;
use std::time::Duration;
use tauri::{Emitter, Manager};

pub struct Watch {
    _watcher: notify::RecommendedWatcher,
}

const NOISE: [&str; 6] = ["/.git/objects/", "/node_modules/", "/target/", "/.gradle/", "/build/", "/dist/"];

pub fn start(app: tauri::AppHandle, root: String) -> notify::Result<Watch> {
    let (tx, rx) = mpsc::channel::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(tx)?;
    watcher.watch(std::path::Path::new(&root), RecursiveMode::Recursive)?;
    std::thread::spawn(move || {
        let mut pending: Vec<String> = vec![];
        let mut git = false;
        loop {
            match rx.recv_timeout(Duration::from_millis(300)) {
                Ok(Ok(ev)) => {
                    for p in ev.paths {
                        let s = p.to_string_lossy().into_owned();
                        if s.contains("/.git/") {
                            git |= s.ends_with("/HEAD") || s.ends_with("/index") || s.contains("/refs/");
                            continue;
                        }
                        if NOISE.iter().any(|n| s.contains(n)) {
                            continue;
                        }
                        if let Some(rel) = s.strip_prefix(&format!("{root}/")) {
                            if !pending.iter().any(|x| x == rel) && pending.len() < 500 {
                                pending.push(rel.to_string());
                            }
                        }
                    }
                }
                Ok(Err(_)) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if !pending.is_empty() || git {
                        if !pending.is_empty() {
                            if let Some(s) = app.try_state::<crate::state::AppState>() {
                                s.invalidate(&root);
                            }
                        }
                        let _ = app.emit("fs", serde_json::json!({ "root": root, "paths": pending, "git": git }));
                        pending = vec![];
                        git = false;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    Ok(Watch { _watcher: watcher })
}
