# HearthIDEA ADE – Änderungen

## 2.0.0-alpha.2 · 2026-12-10

- **Vorschau-Tabs wie in IntelliJ:** Ein Einzelklick auf eine Datei im Projekt-Baum öffnet sie in einem Vorschau-Tab (kursiv), der beim nächsten Klick auf eine andere Datei wiederverwendet wird. Ein Doppelklick auf die Datei oder den Tab – oder eine Änderung in der Datei – heftet den Tab fest an.

## 2.0.0-alpha.1 · 2026-12-09

Erste Version von **HearthIDEA ADE**, dem Nachfolger von Hearth IDE: dieselben Agenten, dieselbe nono-Sandbox, neu gebaut auf Rust, Tauri 2 und React, mit dem Look & Feel von IntelliJ (Islands).

- **IntelliJ-Arbeitsfläche:** Toolfenster links, rechts und unten mit Streifen, Tabs und Optionen-Menü (verschieben, maximieren, ausblenden). Untere Toolfenster gehen über die volle Breite. Titelleiste mit Projekt-, Branch-, Sitzungs- und Run-Widget, Search Everywhere (⇧⇧), Tastenkürzel wie in IntelliJ.
- **Agent-Chat als eigenes Toolfenster** (⌘⇧C, rechts): Sitzungen des Projekts als Tabs mit Statuspunkt, darüber eine kompakte Statuszeile mit Laufzeit, aktueller Tätigkeit, Sandbox-Hinweis und Stopp.
- **Alle Sitzungen auf einen Blick:** Das Sitzungs-Widget in der Titelleiste zählt wartende, arbeitende und fertige Agenten; ⌃⇥ öffnet den Switcher über alle Workspaces. Die Agenten-Übersicht zeigt oben alle aktiven und wartenden Agenten projektübergreifend, darunter aufklappbare Karten pro Projekt mit Statusfiltern und Direkt-Aktionen.
- **CI/CD unten, mit Pipeline-Graph:** GitLab-Pipelines und GitHub Actions als Graph (eine Spalte pro Stage, Wiederholen und manuelle Jobs direkt am Knoten) oder als Liste; das Job-Log öffnet als Popup und springt ans Ende.
- **Git, Commit, Run, Services, Terminal, Find, Tests, Specs, Hooks, Journal, Architektur** als Toolfenster wie in IntelliJ.
- **Einstellungen neu:** Seitenbaum mit Gruppen, Breadcrumb, Suche über einzelne Optionen und „Zurücksetzen“ pro Seite. Neu: Schrift und Zeilenhöhe des Editors, Ligaturen, Zeilennummern, Umbruch, Tab-Breite, Oberflächen-Schriftgröße, Terminal-Optionen, Benachrichtigungen, Tastaturbelegung. Domains, Ports und Ordner der Sandbox werden direkt in der Liste eingegeben.
- **Themes:** Islands Light, Islands Dark, Storm, Solarized Dark, Solarized Light oder wie das System.
- **macOS-Menüleiste** mit Einstellungen (⌘,), Update-Prüfung, Theme und Toolfenstern; das Zahnrad in der Titelleiste öffnet dasselbe Menü.
- HearthIDEA ADE hat eine eigene App-Kennung und läuft neben Hearth IDE. Projektdateien (`.hearth/specs`, `.hearth/steering`, `.hearth/hooks`) sind kompatibel.
