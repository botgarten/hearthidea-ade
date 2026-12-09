// English source strings, German translations. `t("Commit")` → "Commit" / "Committen".
import { get, useStore } from "./store";
import { DE2 } from "./i18n-de2";

const DE: Record<string, string> = {
  "Project": "Projekt", "Agents": "Agenten", "Commit": "Commit", "Specs": "Specs", "Agent Hooks": "Agent-Hooks",
  "Journal": "Journal", "Architecture": "Architektur", "CI/CD": "CI/CD", "Notifications": "Benachrichtigungen",
  "Run": "Run", "Services": "Services", "Git": "Git", "Terminal": "Terminal", "Find": "Suchen", "Tests": "Tests",
  "Open Project…": "Projekt öffnen…", "Clone Repository…": "Repository klonen…", "Recent Projects": "Zuletzt geöffnet",
  "New Agent Session…": "Neue Agent-Sitzung…", "New Agent Session": "Neue Agent-Sitzung", "Start": "Starten", "Cancel": "Abbrechen",
  "Settings…": "Einstellungen…", "Settings": "Einstellungen", "Search Everywhere": "Überall suchen",
  "Changes": "Änderungen", "Unversioned Files": "Unversionierte Dateien", "Staged": "Vorgemerkt",
  "Commit Message": "Commit-Nachricht", "Commit and Push…": "Commit und Push…", "Amend": "Amend",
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
  "No changes": "Keine Änderungen", "Welcome to HearthIDEA": "Willkommen bei HearthIDEA",
};

export function t(s: string): string {
  return get().prefs.lang === "de" ? DE[s] ?? DE2[s] ?? s : s;
}

/** Re-render on language change. */
export function useT() {
  useStore((s) => s.prefs.lang);
  return t;
}
