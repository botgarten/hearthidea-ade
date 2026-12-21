//! Native menu bar (macOS app menu with "Settings…"). Custom items are forwarded to the
//! frontend as `menu` events carrying the item id (handled in `src/lib/mainMenu.ts`).

use tauri::menu::{AboutMetadata, Menu, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Runtime};

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let item = |id: &str, label: &str, accel: Option<&str>| {
        let mut b = MenuItemBuilder::with_id(id, label);
        if let Some(a) = accel {
            b = b.accelerator(a);
        }
        b.build(app)
    };

    let hearth = SubmenuBuilder::new(app, "HIDE")
        .about(Some(AboutMetadata { name: Some("HIDE".into()), ..Default::default() }))
        .item(&item("updates", "Check for Updates…", None)?)
        .separator()
        .item(&item("settings", "Settings…", Some("CmdOrCtrl+,"))?)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;

    let file = SubmenuBuilder::new(app, "File")
        .item(&item("open", "Open Project…", None)?)
        .item(&item("close", "Close Project", None)?)
        .separator()
        .item(&item("newAgent", "New Agent Session…", None)?)
        .build()?;

    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;

    let theme = SubmenuBuilder::new(app, "Theme")
        .item(&item("theme:light", "Islands Light", None)?)
        .item(&item("theme:dark", "Islands Dark", None)?)
        .item(&item("theme:storm", "Storm", None)?)
        .item(&item("theme:solarized-dark", "Solarized Dark", None)?)
        .item(&item("theme:solarized-light", "Solarized Light", None)?)
        .separator()
        .item(&item("theme:system", "Sync with OS", None)?)
        .build()?;

    let view = SubmenuBuilder::new(app, "View")
        .item(&item("view:agents", "Agents View", None)?)
        .item(&item("view:classic", "Classic View", None)?)
        .separator()
        .item(&theme)
        .item(&item("compact", "Compact Mode", None)?)
        .separator()
        .item(&item("tw:project", "Project", None)?)
        .item(&item("tw:chat", "Agent Chat", None)?)
        .item(&item("tw:agents", "Agents", None)?)
        .item(&item("tw:commit", "Commit", None)?)
        .item(&item("tw:git", "Git", None)?)
        .item(&item("tw:run", "Run", None)?)
        .item(&item("tw:ci", "CI/CD", None)?)
        .item(&item("tw:terminal", "Terminal", None)?)
        .separator()
        .item(&item("search", "Search Everywhere", None)?)
        .build()?;

    let window = SubmenuBuilder::new(app, "Window")
        .minimize()
        .maximize()
        .fullscreen()
        .separator()
        .close_window()
        .build()?;

    Menu::with_items(app, &[&hearth, &file, &edit, &view, &window])
}

pub fn forward<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let _ = app.emit("menu", id);
}
