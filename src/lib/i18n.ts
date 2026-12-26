// English source strings, German translations. `t("Commit")` → "Commit" / "Committen".
import { get, useStore } from "./store";
import { DE2 } from "./i18n-de2";
import { isWindows, kbd } from "./platform";

const DE: Record<string, string> = {
  "Project": "Projekt", "Agents": "Agenten", "Commit": "Commit", "Specs": "Specs", "Agent Hooks": "Agent-Hooks",
  "Journal": "Journal", "Architecture": "Architektur", "CI/CD": "CI/CD", "Notifications": "Benachrichtigungen",
  "Run": "Run", "Services": "Services", "Git": "Git", "Terminal": "Terminal", "Find": "Suchen", "Tests": "Tests",
  "Open Project…": "Projekt öffnen…", "Clone Repository…": "Repository klonen…", "Recent Projects": "Zuletzt geöffnet",
  "New Agent Session…": "Neue Agent-Sitzung…", "New Agent Session": "Neue Agent-Sitzung", "Start": "Starten", "Cancel": "Abbrechen",
  "Settings…": "Einstellungen…", "Settings": "Einstellungen", "Search Everywhere": "Überall suchen",
  "Changes": "Änderungen", "Unversioned Files": "Unversionierte Dateien", "Staged": "Vorgemerkt",
  "Commit Message": "Commit-Nachricht", "Commit and Push…": "Commit und Push…", "Amend": "Letzten Commit ändern",
  "Generate Commit Message": "Commit-Nachricht erzeugen", "Rollback": "Zurücksetzen", "Refresh": "Aktualisieren",
  "Log": "Log", "Branches": "Branches", "Stashes": "Stashes", "Console": "Konsole",
  "Pull Requests": "Pull Requests", "Merge Requests": "Merge Requests", "Fetch": "Fetch", "Pull": "Pull", "Push": "Push",
  "Update Project…": "Projekt aktualisieren…", "New Branch…": "Neuer Branch…", "Checkout": "Auschecken",
  "Rerun": "Erneut ausführen", "Stop": "Stoppen", "Soft-Wrap": "Umbruch", "Scroll to the End": "Ans Ende scrollen",
  "Clear All": "Alle leeren", "Health": "Health", "Port": "Port", "Open in Browser": "Im Browser öffnen",
  "No services found": "Keine Services gefunden", "Nothing is running": "Es läuft nichts",
  "Run configurations": "Run-Konfigurationen", "Tasks": "Tasks", "Profile": "Profil",
  "Sessions": "Sitzungen", "Board": "Board", "Needs input": "Wartet auf Eingabe", "Running": "Läuft",
  "Done": "Fertig", "Idle": "Bereit", "Inactive": "Inaktiv", "Blocked": "Blockiert",
  "Stop Session": "Sitzung stoppen", "Resume Session": "Sitzung fortsetzen", "Remove Session": "Sitzung entfernen",
  "Rename…": "Umbenennen…", "Send": "Senden", "Prompt for the agent…": "Prompt für den Agenten…",
  "Sandbox": "Sandbox", "Appearance": "Darstellung", "General": "Allgemein", "Credentials": "Zugangsdaten",
  "Projects": "Projekte", "Updates": "Updates", "Language": "Sprache", "Theme": "Theme",
  "Save": "Speichern", "OK": "OK", "Apply": "Anwenden", "Close": "Schließen", "Delete": "Löschen",
  "New File…": "Neue Datei…", "New Directory…": "Neues Verzeichnis…", "Move to Trash": "In den Papierkorb",
  "Reveal in Finder": "Im Finder zeigen", "Copy Path": "Pfad kopieren", "Find Usages": "Verwendungen suchen",
  "Go to Declaration": "Gehe zu Deklaration", "Find in Files…": "In Dateien suchen…",
  "Requirements": "Anforderungen", "Design": "Design", "Approve": "Freigeben", "New Spec…": "Neue Spec…",
  "Pipelines": "Pipelines", "Jobs": "Jobs", "Token": "Token", "Retry": "Erneut versuchen",
  "Passed": "Bestanden", "Failed": "Fehlgeschlagen", "Skipped": "Übersprungen", "Coverage": "Abdeckung",
  "No changes": "Keine Änderungen",
};

export function t(s: string): string {
  const de = get().prefs.lang === "de";
  if (isWindows) {
    const own = WINDOWS[s];
    if (own) return de ? own[1] : own[0];
    return windowsWords(de ? DE[s] ?? DE2[s] ?? s : s, de);
  }
  return de ? DE[s] ?? DE2[s] ?? s : s;
}

/** Windows: sentences whose facts differ there (no credential proxy), English and German. */
const WINDOWS: Record<string, [string, string]> = {
  "API keys stay in the macOS Keychain. With an upstream URL the sandbox injects them through nono's proxy, so agents never see the secret.": [
    "API keys stay in the Windows Credential Manager. Windows has no credential proxy: the sandbox gets them as environment variables, so agents can read them.",
    "API-Schlüssel bleiben in der Windows-Anmeldeinformationsverwaltung. Windows hat keinen Proxy für Zugangsdaten: Die Sandbox bekommt sie als Umgebungsvariablen, Agenten können sie also lesen.",
  ],
};

/** Windows: the names of the macOS parts in the same sentences (sandbox, keychain, Finder). */
function windowsWords(text: string, de: boolean): string {
  // Shortcuts inside a sentence ("paste it with ⌘V") in Windows notation.
  text = text.replace(/[⌘⌃⌥⇧]+\S/g, (s) => kbd(s));
  if (!/nono|macOS|Keychain|Schlüsselbund|Finder/.test(text)) return text;
  return de
    ? text
        .replace(/nono-Sandbox/g, "Windows-Sandbox")
        .replace(/macOS-Schlüsselbund|Schlüsselbund/g, "Windows-Anmeldeinformationsverwaltung")
        .replace(/Finder/g, "Explorer")
        .replace(/macOS/g, "Windows")
        .replace(/\bnono\b/g, "Sandbox")
    : text
        .replace(/nono sandbox/g, "Windows sandbox")
        .replace(/macOS Keychain|Keychain/g, "Windows Credential Manager")
        .replace(/Finder/g, "Explorer")
        .replace(/macOS/g, "Windows")
        .replace(/\bnono\b/g, "sandbox");
}

/** Re-render on language change. */
export function useT() {
  useStore((s) => s.prefs.lang);
  return t;
}
