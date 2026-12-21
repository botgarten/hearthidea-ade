// The app menu shared by the macOS menu bar ("menu" events from Rust) and the title bar's gear.
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, on, BREW_UPGRADE, type UpdateInfo } from "./ipc";
import { get, set, setPrefs } from "./store";
import { attempt, chooseProject, closeProject, notify, setView, showToolWindow, toggleToolWindow, toggleView } from "./actions";
import { t } from "./i18n";
import { openWhatsNew } from "../features/whatsnew/whatsNew";
import { THEMES, type ThemeId } from "./themes";
import type { MenuItem } from "../ui";

export function openSettings(page = "appearance") {
  set({ settingsOpen: page });
}

/** How to get an available update: `brew upgrade` for the Homebrew cask, else the release page. */
export function updateAction(u: UpdateInfo): { label: string; run: () => void } {
  if (u.homebrew) {
    return {
      label: t("Copy brew command"),
      run: () => void navigator.clipboard.writeText(BREW_UPGRADE).then(() => notify("success", t("Copied"), BREW_UPGRADE)),
    };
  }
  return { label: t("Download"), run: () => void openUrl(u.download) };
}

export function notifyUpdate(u: UpdateInfo) {
  notify("info", `${t("Version")} ${u.latest} ${t("is available")}`, u.homebrew ? `${t("Update with Homebrew:")} ${BREW_UPGRADE}` : undefined, updateAction(u));
}

export async function checkForUpdates() {
  const u = await attempt(() => api.checkUpdate());
  if (!u) return;
  if (u.available) notifyUpdate(u);
  else notify("success", t("HIDE is up to date."));
}

/** Handles ids sent by the native menu (src-tauri/src/menu.rs). */
export function runMenuCommand(id: string) {
  if (id.startsWith("theme:")) return setPrefs({ theme: id.slice(6) as ThemeId });
  if (id.startsWith("view:")) return setView(id === "view:classic" ? "classic" : "agents");
  if (id.startsWith("settings:")) return openSettings(id.slice(9));
  if (id.startsWith("tw:")) return toggleToolWindow(id.slice(3) as never);
  switch (id) {
    case "settings": return openSettings();
    case "updates": return void checkForUpdates();
    case "open": return void chooseProject();
    case "close": return void closeProject();
    case "newAgent": return get().project && set({ dialog: { kind: "startAgent" } });
    case "sessions": return showToolWindow("chat");
    case "search": return get().project && set({ searchOpen: "all" });
    case "compact": return setPrefs({ compact: !get().prefs.compact });
  }
}

/** IntelliJ's title bar gear: settings, theme, view options and updates. */
export function gearMenu(): MenuItem[] {
  const { prefs } = get();
  return [
    { label: t("Settings…"), icon: "settings", shortcut: "⌘,", run: () => openSettings() },
    { label: t("Keymap"), run: () => openSettings("keymap") },
    { separator: true },
    { label: prefs.view === "agents" ? t("Switch to Classic View") : t("Switch to Agents View"), icon: prefs.view === "agents" ? "editor-only" : "agents", shortcut: "⌥⌘A", run: toggleView },
    {
      label: t("Theme"), icon: "layout",
      children: [
        ...THEMES.map((th) => ({ label: th.name, checked: prefs.theme === th.id, run: () => setPrefs({ theme: th.id }) })),
        { separator: true },
        { label: t("Sync with OS"), checked: prefs.theme === "system", run: () => setPrefs({ theme: "system" }) },
      ],
    },
    {
      label: t("Language"),
      children: [
        { label: "English", checked: prefs.lang === "en", run: () => setPrefs({ lang: "en" }) },
        { label: "Deutsch", checked: prefs.lang === "de", run: () => setPrefs({ lang: "de" }) },
      ],
    },
    { label: t("Compact Mode"), checked: prefs.compact, run: () => setPrefs({ compact: !prefs.compact }) },
    { separator: true },
    { label: t("Sandbox…"), icon: "locked", run: () => openSettings("sandbox") },
    { label: t("Credentials…"), icon: "unlocked", run: () => openSettings("credentials") },
    { separator: true },
    { label: t("What's New…"), run: () => openWhatsNew() },
    { label: t("Check for Updates…"), icon: "update", run: () => void checkForUpdates() },
  ];
}

/** Native menu bar → runMenuCommand. Returns the unlisten function. */
export function listenMenu() {
  return on<string>("menu", runMenuCommand);
}
