//! Project files for the Project tool window and the editor. Paths are relative to the
//! project root and never leave it.

use super::{HearthError, HearthResult, blocking, root};
use crate::state::AppState;
use serde::Serialize;
use std::path::Path;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    root: String,
    name: String,
    is_repo: bool,
}

#[tauri::command]
pub async fn project_open(state: State<'_, AppState>, path: String) -> HearthResult<ProjectInfo> {
    let r = root(&path)?;
    let name = Path::new(&r).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| r.clone());
    if !state.watchers.lock().contains_key(&r) {
        if let Ok(w) = crate::watch::start(state.app.clone(), r.clone()) {
            state.watchers.lock().insert(r.clone(), w);
        }
    }
    let r2 = r.clone();
    let is_repo = blocking(move || hearth_git::host::toplevel(&r2).is_some()).await?;
    Ok(ProjectInfo { root: r, name, is_repo })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    name: String,
    path: String,
    dir: bool,
    /// Build output and dependencies, shown dimmed like IntelliJ's excluded folders.
    excluded: bool,
    symlink: bool,
}

const EXCLUDED: [&str; 10] = ["node_modules", "target", "build", "dist", ".build", ".gradle", "out", ".next", "vendor", ".venv"];

fn safe(root: &str, rel: &str) -> HearthResult<std::path::PathBuf> {
    if rel.is_empty() {
        return Ok(Path::new(root).to_path_buf());
    }
    hearth_core::paths::safe_relative(root, rel).ok_or_else(|| HearthError::invalid("Path outside the project."))
}

#[tauri::command]
pub async fn fs_list(directory: String, path: String) -> HearthResult<Vec<Entry>> {
    let r = root(&directory)?;
    blocking(move || {
        let dir = safe(&r, &path)?;
        let mut out = vec![];
        for e in std::fs::read_dir(&dir)?.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name == ".git" || name == ".DS_Store" {
                continue;
            }
            let ft = e.file_type()?;
            let symlink = ft.is_symlink();
            let is_dir = if symlink { e.path().is_dir() } else { ft.is_dir() };
            let rel = if path.is_empty() { name.clone() } else { format!("{path}/{name}") };
            out.push(Entry { excluded: is_dir && EXCLUDED.contains(&name.as_str()), name, path: rel, dir: is_dir, symlink });
        }
        out.sort_by(|a, b| (!a.dir, a.name.to_lowercase()).cmp(&(!b.dir, b.name.to_lowercase())));
        Ok(out)
    })
    .await?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    text: Option<String>,
    binary: bool,
    too_large: bool,
    size: u64,
    /// Images are shown in an image viewer (data URL).
    image: Option<String>,
}

#[tauri::command]
pub async fn fs_read(directory: String, path: String) -> HearthResult<FileContent> {
    let r = root(&directory)?;
    blocking(move || {
        let p = safe(&r, &path)?;
        let size = std::fs::metadata(&p)?.len();
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ["png", "jpg", "jpeg", "gif", "webp", "ico", "bmp", "svg"].contains(&ext.as_str()) && size < 20_000_000 {
            use base64::Engine;
            let data = std::fs::read(&p)?;
            let mime = match ext.as_str() {
                "svg" => "image/svg+xml",
                "jpg" | "jpeg" => "image/jpeg",
                "ico" => "image/x-icon",
                e => return Ok(FileContent { text: None, binary: true, too_large: false, size, image: Some(format!("data:image/{e};base64,{}", base64::engine::general_purpose::STANDARD.encode(data))) }),
            };
            return Ok(FileContent { text: None, binary: true, too_large: false, size, image: Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(data))) });
        }
        if size > 20_000_000 {
            return Ok(FileContent { text: None, binary: false, too_large: true, size, image: None });
        }
        let data = std::fs::read(&p)?;
        if data.iter().take(8000).any(|b| *b == 0) {
            return Ok(FileContent { text: None, binary: true, too_large: false, size, image: None });
        }
        Ok(FileContent { text: Some(String::from_utf8_lossy(&data).into_owned()), binary: false, too_large: false, size, image: None })
    })
    .await?
}

#[tauri::command]
pub async fn fs_write(directory: String, path: String, text: String) -> HearthResult<()> {
    let r = root(&directory)?;
    blocking(move || {
        let p = safe(&r, &path)?;
        if std::fs::symlink_metadata(&p).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
            return Err(HearthError::invalid("HIDE doesn't write through symbolic links."));
        }
        std::fs::write(p, text)?;
        Ok(())
    })
    .await?
}

#[tauri::command]
pub async fn fs_create(directory: String, path: String, dir: bool) -> HearthResult<()> {
    let r = root(&directory)?;
    blocking(move || {
        let p = safe(&r, &path)?;
        if p.exists() {
            return Err(HearthError::invalid(format!("“{path}” already exists.")));
        }
        if dir {
            std::fs::create_dir_all(p)?;
        } else {
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(p, "")?;
        }
        Ok(())
    })
    .await?
}

#[tauri::command]
pub async fn fs_rename(directory: String, from: String, to: String) -> HearthResult<()> {
    let r = root(&directory)?;
    blocking(move || {
        let (a, b) = (safe(&r, &from)?, safe(&r, &to)?);
        if b.exists() {
            return Err(HearthError::invalid(format!("“{to}” already exists.")));
        }
        std::fs::rename(a, b)?;
        Ok(())
    })
    .await?
}

/// Windows: into the Recycle Bin (undoable), without the shell's own dialogs.
#[cfg(windows)]
fn recycle(path: &Path) -> HearthResult<()> {
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW,
    };
    // Backslashes, double NUL-terminated.
    let wide: Vec<u16> = path.to_string_lossy().replace('/', "\\").encode_utf16().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: wide.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    // SAFETY: `wide` outlives the call; the struct is fully initialised.
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 || op.fAnyOperationsAborted != 0 {
        return Err(HearthError::Io(format!("Can't move {} to the Recycle Bin (error {code}).", path.display())));
    }
    Ok(())
}

/// Moves to the Trash (Finder; Windows: the Recycle Bin), never deletes for good.
#[tauri::command]
pub async fn fs_trash(directory: String, paths: Vec<String>) -> HearthResult<()> {
    let r = root(&directory)?;
    blocking(move || {
        for path in paths {
            let p = safe(&r, &path)?;
            #[cfg(windows)]
            {
                recycle(&p)?;
                continue;
            }
            #[allow(unreachable_code)]
            let script = format!(
                "tell application \"Finder\" to delete (POSIX file \"{}\" as alias)",
                p.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"")
            );
            let out = std::process::Command::new("/usr/bin/osascript").args(["-e", &script]).output()?;
            if !out.status.success() {
                return Err(HearthError::Io(String::from_utf8_lossy(&out.stderr).trim().to_string()));
            }
        }
        Ok(())
    })
    .await?
}

#[tauri::command]
pub async fn fs_reveal(directory: String, path: String) -> HearthResult<()> {
    let r = root(&directory)?;
    let p = safe(&r, &path)?;
    if cfg!(windows) {
        // Explorer with the item selected (its argument parser wants backslashes, no quotes around the switch).
        let mut c = std::process::Command::new("explorer.exe");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.raw_arg(format!("/select,\"{}\"", p.to_string_lossy().replace('/', "\\")));
        }
        c.spawn()?;
        return Ok(());
    }
    std::process::Command::new("/usr/bin/open").arg("-R").arg(p).spawn()?;
    Ok(())
}
