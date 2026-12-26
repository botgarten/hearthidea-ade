# HIDE – Änderungen

## 2.15.0 · 2026-12-26

- **Kommentare im Diff:** An jede Zeile eines Diffs lässt sich ein Kommentar für den Agenten schreiben, auch über mehrere Dateien hinweg. „An Agent senden“ schickt alle zusammen. Diffs haben jetzt Syntaxfarben, heben die geänderten Wörter hervor und springen mit <kbd>F7</kbd> und <kbd>⇧F7</kbd> von Änderung zu Änderung.
- **Checkpoints:** HIDE sichert die Projektdateien vor jedem Durchgang eines Agenten, außerhalb deines Repositorys. An jeder eigenen Chat-Nachricht stehen „Änderungen seitdem“ und „Dateien zurücksetzen…“, die ganze Liste öffnet das Zurück-Symbol der Sitzung. Zurücksetzen lässt sich rückgängig machen. Ignorierte Dateien und verschachtelte Repositorys sind nicht dabei.
- **Agenten im eigenen Worktree:** Eine neue Sitzung kann auf einem eigenen Branch in einem eigenen Ordner neben dem Projekt arbeiten, so stören sich mehrere Agenten nicht. Über der Sitzung stehen die Wege zurück: zum Projekt, in den Ausgangs-Branch mergen, Worktree entfernen.
- **Mehr vom Language Server:** <kbd>⌘B</kbd> und <kbd>⌘</kbd>-Klick springen genau zur Deklaration, die Maus über einem Symbol zeigt Typ und Dokumentation, <kbd>⇧F6</kbd> benennt im ganzen Projekt um, <kbd>⌥⌘L</kbd> formatiert die Datei.
- **Git Blame:** Rechtsklick auf die Zeilennummern › „Mit Git Blame annotieren“ zeigt, wer jede Zeile zuletzt geändert hat; ein Klick öffnet den Commit.
- **Merge-Konflikte lösen:** Ein Doppelklick auf eine Konfliktdatei im Commit-Fenster zeigt beide Seiten nebeneinander; das Ergebnis lässt sich bearbeiten oder dem Agenten übergeben. Dateien mit offenen Konflikten lassen sich nicht mehr versehentlich committen.
- **Bilder im Chat:** Screenshots lassen sich in den Chat einfügen, hineinziehen oder auswählen.
- **Oberfläche:** Besser lesbare Texte in allen Themes, nichts wird bei schmalen Fenstern mehr abgeschnitten, auf Wunsch Namen unter den Symbolen der Toolfenster, selten genutzte liegen unter „Mehr“.

## 2.14.0 · 2026-12-21

- **Chat merkt sich Modus, Modell und Aufwand:** Was du im Chatfenster einstellst, bleibt beim Neustart einer Sitzung erhalten und gilt als Vorgabe für neue Chat-Sitzungen desselben Agenten (Claude Code, Codex, Copilot). Ein Modell oder Aufwand aus dem Startdialog hat Vorrang.
- **Mehr Platz im Chat:** Verlauf und Eingabe nutzen die volle Breite des Fensters; das Eingabefeld ist von Anfang an drei Zeilen hoch und wächst beim Schreiben weiter.

## 2.13.0 · 2026-12-21

- **Experimentell – natives Chatfenster für Codex:** Codex-Sitzungen lassen sich jetzt wie Copilot und Claude Code als Chat führen, mit Modell, Aufwand und Modus (Fragen, Änderungen annehmen, Auto), Freigaben als Karten, Diffs, Plan, Kontextanzeige sowie `/review` und `/compact`. Nachrichten lassen sich in den laufenden Durchgang nachreichen. Der Wechsel zum Terminal und zurück setzt dieselbe Unterhaltung fort. Einschalten unter Einstellungen › Werkzeuge › Agenten oder pro Sitzung im Startdialog.
- **Behoben:** Codex startet jetzt auch, wenn es mit dem Installer von OpenAI installiert wurde (Programm unter `~/.codex/packages`).

## 2.12.0 · 2026-12-21

- **Neue Agenten-Ansicht (Standard):** Der Agent steht in der Mitte, links Specs und die Übersicht aller Sitzungen, rechts Dateien, Commit und weitere Toolfenster mit dem Editor darunter. Der Editor erscheint, sobald eine Datei geöffnet wird, und lässt sich ausblenden, ohne Tabs zu schließen. Run, Terminal, Git und die übrigen Toolfenster öffnen sich weiter unten. Terminal oder Chat und Journal sind Seiten derselben Sitzung.
- **Klassische Ansicht:** Das bisherige Layout bleibt unverändert. Umschalten über das Fenster-Symbol in der Titelleiste, mit <kbd>⌥⌘A</kbd>, im Menü „View“ oder unter Einstellungen › Darstellung. Jede Ansicht merkt sich ihr eigenes Layout; offene Dateien und Sitzungen bleiben beim Wechsel erhalten.
- **Spec-Driven Development auf der Bühne:** Eine Spec zeigt ihre Schritte als durchgehende Leiste und sagt, wer am Zug ist („Du bist dran“ oder „Agent ist dran“). Dokument und Freigabe stehen direkt neben dem Agenten, der daran arbeitet.
- **Neue Sitzung per Prompt:** „Neue Sitzung“ öffnet eine Startseite: Aufgabe beschreiben, Agent wählen, starten.
- **Neuigkeiten nach dem Update:** Nach einem Update zeigt HIDE, was sich geändert hat. Erneut öffnen lässt sich das im Zahnrad-Menü und unter Einstellungen › Updates.

## 2.11.1 · 2026-12-17

- **Maximieren jetzt mit <kbd>⇧⌘.</kbd>** (auf deutschen Tastaturen also <kbd>⇧⌘:</kbd>). Das Kürzel <kbd>⇧⌘#</kbd> aus 2.11.0 funktionierte nicht zuverlässig. Die App erkennt jetzt die Taste selbst, unabhängig davon, welches Zeichen das Tastaturlayout meldet.

## 2.11.0 · 2026-12-17

- **Neuer Name: HIDE.** Aus „HearthIDEA ADE“ wird „HIDE“, in der App und auf der Website. Die App heißt jetzt `HIDE.app`; Einstellungen, Sitzungen und Zugangsdaten bleiben erhalten. `install.sh` entfernt die App unter dem alten Namen. Repository, Homebrew-Cask und Download behalten ihre Adressen.
- **Tabs mit dem Mausrad scrollen:** Passen nicht alle Tabs in die Leiste, scrollt das Mausrad sie seitlich, im Editor und in allen Toolfenstern. Der letzte Tab verschwindet nicht mehr unter den Aktionen im Kopf des Fensters.
- **Maximieren mit <kbd>⇧⌘#</kbd>:** Das Kürzel ersetzt <kbd>⇧⌘'</kbd>, das auf deutschen Tastaturen nicht funktionierte. Es maximiert jetzt auch den Editor; bisher blieb das Fenster dann leer.

## 2.10.0 · 2026-12-16

- **Architektur-Diagramme in neuem Look:** Mermaid-Flowcharts erscheinen im Architektur-Fenster als Architekturmodell. Elemente haben je nach Typ eigene Farben und Formen (Person, App, Service, Datenbank als Zylinder, Queue/Events, Fremdsystem). `subgraph`s werden zu farbigen Bereichen, Kanten laufen orthogonal mit Beschriftung. Den Typ erkennt HearthIDEA an einer Klasse (`:::database`), am Typwort in der zweiten Zeile (`"Orders<br/>service · Go"`), an der Form oder an Stichwörtern wie Kafka oder Postgres. Das Layout übernimmt ELK.
- **Diagramme selbst anordnen:** Kästen und ganze Bereiche lassen sich verschieben. Bereiche wachsen mit, betroffene Kanten werden um andere Kästen herum neu gezogen, und die Anordnung bleibt gespeichert, solange sich nur Texte ändern. „Automatisch anordnen“ verwirft sie wieder. Ein Klick hebt ein Element mit seinen Nachbarn hervor, ein Doppelklick springt zur Definition im Markdown. In der Toolbar lassen sich Bereiche ausblenden und die Richtung wechseln, über die Legende Elementtypen.
- **Mermaid im App-Design:** Sequenz- und andere Diagramme zeichnet weiterhin Mermaid, jetzt in den Farben des gewählten Themes. Ein Button schaltet auch Flowcharts auf einfaches Mermaid zurück.

## 2.9.2 · 2026-12-16

- **Commit: mehrere Dateien auf einmal:** Im Commit-Fenster wählt <kbd>⌘</kbd>-Klick weitere Dateien aus, <kbd>⇧</kbd>-Klick einen Bereich, <kbd>⌘A</kbd> alle; die Leertaste nimmt die Auswahl in den Commit auf oder heraus. „Vormerken“, „Nicht mehr vormerken“ und „Zurücksetzen…“ im Kontextmenü gelten für alle ausgewählten Dateien.
- **Commit: Vormerkung zurücknehmen:** Vorgemerkte Änderungen haben im Kontextmenü „Nicht mehr vormerken“. Eine neu vorgemerkte Datei wandert damit zurück zu den unversionierten Dateien; das klappt jetzt auch vor dem ersten Commit eines Repositorys.

## 2.9.1 · 2026-12-16

- **Behoben – Chat: Antwort unter „task_complete“:** GitHub Copilot schließt Durchläufe (besonders im Autopilot) mit dem Werkzeug `task_complete` ab. Steckte die Antwort darin, erschien sie als zugeklappte Werkzeug-Karte und als Rohtext. Sie steht jetzt direkt als Antwort im Chat; das leere Abschluss-Werkzeug wird nicht mehr angezeigt.
- **Chat: Antworten formatiert wie in der CLI:** Markdown mit Tabellen (scrollbar, mit Kopfzeile), Hervorhebungen, Listen, Zitaten und Trennlinien; einzelne Zeilenumbrüche bleiben erhalten.

## 2.9.0 · 2026-12-16

- **Experimentell – natives Chatfenster für GitHub Copilot CLI:** Copilot-Sitzungen lassen sich statt im Terminal als Chat führen. Es gibt Modell-, Modus- und Effort-Auswahl, Slash-Befehle mit Vervollständigung, Diffs der Änderungen, einen Plan, Freigaben als Karten mit „Erlauben / Immer / Ablehnen“, Rückfragen als Formular und eine Anzeige des Kontextfensters. Die CLI läuft weiter in der nono-Sandbox (Agent Client Protocol, `copilot --acp`). Einschalten unter Einstellungen › Werkzeuge › Agenten › Experimentell oder im Startdialog („Ansicht: Chat“). Jede Sitzung wechselt per Toolbar-Button zwischen Chat und Terminal und setzt dabei dieselbe Unterhaltung fort.
- **Experimentell – natives Chatfenster für Claude Code:** Claude-Code-Sitzungen lassen sich ebenfalls als Chat führen, mit Modell, Aufwand und Modus (Fragen, Änderungen annehmen, Plan, Auto), Freigaben als Karten („Erlauben“, „Alle Änderungen in dieser Sitzung erlauben“, „Ablehnen“), Rückfragen von Claude als Formular, Plan-Freigabe, Diffs und Kontextanzeige. Claude läuft dafür im Protokoll des Agent SDK (`claude -p --input-format stream-json …`) in der nono-Sandbox; HearthIDEA übersetzt es in dieselbe Chat-Ansicht. Die Sitzung bleibt eine normale Claude-Sitzung und lässt sich im Terminal fortsetzen. Einschalten unter Einstellungen › Werkzeuge › Agenten › Experimentell.
- **Einstellungen der GitHub Copilot CLI:** Neue Seite unter Werkzeuge › Agenten. Dort lassen sich Modell, Denkaufwand, Freigabemodus, erlaubte und gesperrte URLs, Gedächtnis, MCP-Server und Skills einstellen, für den Nutzer, das Repository oder lokal. Alle weiteren Schlüssel aus `copilot help config` sind ebenfalls setzbar. HearthIDEA schreibt sie mit `copilot config` in der Sandbox. Erreichbar auch über das Zahnrad in jeder Copilot-Sitzung.
- **Copilot im Vordergrund:** GitHub Copilot CLI steht im Startdialog an erster Stelle, und der leere Agent-Chat bietet „GitHub Copilot starten“ direkt an. „Anmelden…“ führt jetzt `copilot login` aus.

## 2.8.2 · 2026-12-15

- **Behoben – Commit-Nachricht mit Copilot und OpenCode:** „Generieren“ im Commit-Tab meldete bei GitHub Copilot CLI und OpenCode als Standard-Agent „Can't generate a commit message“. Beide schreiben die Nachricht jetzt wie Claude Code, Codex und Gemini in einem einmaligen Lauf ohne Werkzeuge; OpenCode legt dafür keine sichtbare Sitzung an.

## 2.8.1 · 2026-12-15

- **Behoben – Copilot-Sitzung fortsetzen:** „Sitzung fortsetzen“ lud bei GitHub Copilot CLI einen leeren Chat. HearthIDEA vergibt jetzt beim ersten Start eine Session-ID (`--session-id`) und setzt damit genau die Unterhaltung dieses Fensters fort. Sitzungen, die vor diesem Update gestartet wurden, beginnen einmal neu.

## 2.8.0 · 2026-12-14

- **Einstellungen teilen:** Im Einstellungsdialog gibt es „Exportieren…“ und „Importieren…“. Die Datei enthält erlaubte Domains, lokale Ports, die Ordner für alle Projekte sowie Darstellung und Editor. Zugangsdaten, projektspezifische Regeln und Sicherheitsschalter sind nie enthalten. Der Import ergänzt nur und zeigt jeden Eintrag vor dem Übernehmen.
- **Confluence Cloud und andere Basic-Anmeldungen:** Zugangsdaten können als „E-Mail und API-Token (Basic)“ angelegt werden. Agenten schicken den Platzhalter als Passwort, nono setzt außen die echten Daten ein.
- **Agent zuerst:** „Agents“ steht in der linken Leiste oben und ist bei Neuinstallationen geöffnet. Der Agent Chat hat ein eigenes Icon (Sprechblase).
- **Behoben – Agent startet nicht mit Zugangsdaten:** nono lehnte den Schlüsselbund-Namen wegen des Punkts ab. Vorhandene Secrets werden übernommen.
- **Behoben – lange Tokens:** Secrets wurden beim Speichern nach 128 Zeichen abgeschnitten. **Längere Tokens bitte einmal neu eingeben** („Ersetzen…“).
- **Behoben – Variablen ohne Upstream-URL** ließen sich nicht anlegen.
- **Behoben – Ordnerfreigaben:** Gültige Ordner unter „Alle Projekte“ ließen sich nicht speichern, und Pfade mit `~/…` wurden ignoriert.
- **Behoben – Spec-Driven Modus:** Der Button „Finale Freigabe“ war immer ausgegraut.

## 2.7.0 · 2026-12-11

- **Markdown scrollt synchron:** In der Ansicht „Editor und Vorschau“ scrollen Quelltext und gerenderte Vorschau gemeinsam, in beide Richtungen. Die Zuordnung läuft über die Quellzeile der Absätze, Überschriften, Listen und Codeblöcke und wird dazwischen interpoliert.

## 2.6.1 · 2026-12-11

- **JDK-Auswahl an passender Stelle:** Die JDK-Auswahl steht nicht mehr unter Sandbox, sondern unter Einstellungen › Languages & Frameworks › Java (JDK). Sie gilt für Builds mit und ohne Sandbox und speichert sofort.

## 2.6.0 · 2026-12-11

- **JDK pro Projekt wählen:** Einstellungen › Sandbox hat den Abschnitt „Java (JDK)“. Das gewählte JDK gilt für Builds (Maven, Gradle) des Projekts als `JAVA_HOME` und steht vorn im `PATH`. Ohne Auswahl nutzt HearthIDEA das `JAVA_HOME` der Login-Shell, sonst den Standard des Build-Tools. Bisher wählte ein per Finder gestartetes HearthIDEA bei Homebrew-Maven stillschweigend das Homebrew-JDK.

## 2.5.1 · 2026-12-11

- **Specs löschen:** Rechtsklick auf eine Spec in der Spec-Liste (oder ⌫) und das Papierkorb-Symbol im Spec-Editor verschieben den Ordner der Spec in den Papierkorb und schließen ihren Tab, im geführten wie im freien Modus. Die projektweite technische Spezifikation bleibt erhalten.

## 2.5.0 · 2026-12-10

- **Geführter Spec-Modus nach KissSDD:** Geführte Specs laufen jetzt in sieben Schritten mit Rücksprung: (1) funktionale Spezifikation (User Stories, Akzeptanzkriterien) und (2) technische Spezifikation parallel, (3) Implementierungsplan durch die KI, (4) Review des Plans durch einen Agent und Freigabe durch dich, (5) Umsetzung mit automatisch ausgeführten Tests, (6) Review der Umsetzung und finale Freigabe, (7) Abschluss mit Commit, Push und Schließen des Issues. „Nächste Iteration“ führt zurück zu Schritt 1; die Reviews wandern nach `history/iteration-N/`.
  - Die technische Spezifikation gilt projektweit (`.hearth/steering/tech.md`) und wird pro Spec freigegeben. Ändert sie sich, zeigt jede Spec das als „geändert“.
  - Plan-Review und Code-Review macht wahlweise der Agent der Sitzung oder ein zweiter Agent (z. B. Codex prüft, was Claude geschrieben hat). Das Urteil aus `review-plan.md` und `review-code.md` erscheint als Chip, „Befunde beheben“ schickt die Befunde zurück an den Agent.
  - Neue Specs lassen sich aus einem offenen GitHub- oder GitLab-Issue anlegen; beim Abschluss schließt HearthIDEA das Issue mit einem Kommentar zum Commit.
  - Der freie Modus (Anforderungen → Design → Tasks wie in Kiro) bleibt; Kiro-Specs ohne `spec.json` öffnen darin.

## 2.4.3 · 2026-12-10

- **Zu .gitignore hinzufügen:** Rechtsklick auf eine unversionierte Datei im Commit-Fenster trägt die Datei, ihren Ordner, den obersten Ordner oder alle Dateien mit ihrer Endung in die `.gitignore` des Repositorys ein.
- **Keine Eclipse-Dateien mehr im Projekt:** Der Java-Sprachserver legt `.project`, `.classpath` und `.settings/` nicht mehr im Projektordner an, sondern in seinem eigenen Arbeitsordner. Sie tauchten sonst als unversionierte Dateien auf.

## 2.4.2 · 2026-12-10

- **Aktuelle Bibliotheken:** Vite 8, Vitest 5, TypeScript 7, xterm 6 (eigene Terminal-Scrollbar), marked 18, mermaid 12; in Rust reqwest 0.13, quick-xml 0.42 (POM- und Testreport-Parser angepasst), notify 9, dirs 7, parking_lot 0.13, sha2 0.11.

## 2.4.1 · 2026-12-10

- **Spring Tools startet wieder:** Der Spring-Boot-Sprachserver brach beim Start mit „Internal error“ ab, weil HearthIDEA `workspace.executeCommand` nicht als Client-Fähigkeit meldete. jdtls lädt außerdem nur noch die fünf Spring-Bundles, die dafür gedacht sind.

## 2.4.0 · 2026-12-10

- **Spring Tools (Spring Boot Language Server):** Neu unter Einstellungen › Language Servers oder direkt im Spring-Fenster installierbar (etwa 81 MB, Open VSX, EPL; braucht Java 25 und jdtls). Das Spring-Fenster zeigt damit Beans und Endpunkte auch **aus dem Code**, ohne laufende App: Annotation, Injection Points mit der passenden Bean, „Injiziert in“, Sprung zur Deklaration und zur Handler-Methode. Umschalter „Code / Laufende App“. `application*.properties` und – wenn installiert – `application*.yml` bekommen Vervollständigung von Spring Tools.
- **Spring-Tool-Fenster:** Für Projekte mit Spring Boot zeigt ein neues Fenster „Spring“ die laufende App über Spring Boot Actuator: **Beans** (eigene oder alle, mit Abhängigkeiten, „Injiziert in“ und Sprung zur Klasse), **Endpunkte** (HTTP-Methode, Pfad, Controller-Methode mit Sprung in den Code), **Health** mit Komponenten und **Umgebung** (aktive Profile, Properties nach Quelle). Aus HearthIDEA gestartete Spring-Boot-Apps geben die nötigen Endpunkte automatisch auf localhost frei; fehlt Actuator, zeigt das Fenster die Abhängigkeit zum Kopieren.
- **Maven: mehrere Goals auf einmal:** ⌘-Klick wählt Phasen und Plugin-Goals dazu, ⇧-Klick einen Bereich; Run, Enter oder Doppelklick führt sie als ein Maven-Aufruf in Lifecycle-Reihenfolge aus (z. B. `clean install`). Der kombinierte Befehl steht oben rechts.
- **Debug › Breakpoints:** Alle Breakpoints des Projekts nach Datei, mit der Quelltextzeile. Einzeln oder pro Datei aktivieren/deaktivieren (deaktivierte bleiben gespeichert), Bedingung bearbeiten, hinspringen, entfernen; dazu „Alle aktivieren/deaktivieren/entfernen“.

## 2.3.1 · 2026-12-10

- **Commit-Fenster:** Lange Dateinamen erzeugen kein seitliches Scrollen mehr; Zeilen passen in die Fensterbreite, gekürzt wird zuerst die Statistik, dann der Ordner, zuletzt der Name (voller Pfad im Tooltip).
- **Überall suchen (Doppel-⇧):** Der aktive Suchmodus ist deutlich markiert – auch beim Wechseln mit Tab –, und das Suchfeld nennt ihn („Dateien suchen“, „Aktionen suchen“ …).

## 2.3.0 · 2026-12-10

- **Java- und Spring-Debugger:** Ein Klick links neben die Zeilennummer setzt einen Breakpoint (Rechtsklick: Bedingung); Breakpoints wandern beim Tippen mit und bleiben pro Projekt gespeichert. „Debug“ im Run-Widget, in Services und im neuen Debug-Toolfenster (⌘5) startet Spring Boot (`spring-boot:run`, `bootRun`) oder Tests (Maven Surefire, Gradle) mit Debug-Agent in der Build-Sandbox; „An Prozess anhängen…“ verbindet sich mit jeder JVM auf einem JDWP-Port. Das Debug-Fenster zeigt Threads, Call-Stack und aufklappbare Variablen, wertet Ausdrücke aus und steuert mit Fortsetzen, Anhalten, Überspringen (F8), Hineinspringen (F7), Herausspringen (⇧F8); die aktuelle Zeile wird im Editor markiert. Grundlage ist Microsofts java-debug im Eclipse JDT Language Server; HearthIDEA lädt es beim ersten Debuggen von Maven Central (feste Version und Prüfsumme).
- **Docker-Container in Services:** Container aller gefundenen Engines – Docker Desktop, Lima (Docker-Template oder containerd/nerdctl), Colima, OrbStack, Rancher Desktop – mit Status, Compose-Projekt und klickbaren Ports. Starten, Stoppen, Neustarten, Entfernen, Log mit Live-Aktualisierung und „Neuer Container…“ (Image, Name, Ports, Umgebung, Volumes, Befehl, automatischer Neustart). Gestoppte Lima-VMs lassen sich starten, ohne Engine bietet HearthIDEA an, eine Lima-VM mit Docker anzulegen.
- **Geteilte Toolfenster:** Links, rechts und unten kann ein zweites Toolfenster neben dem ersten stehen (Rechtsklick aufs Symbol in der Leiste oder ⋮ › „Geteilt anzeigen“), nebeneinander oder übereinander, mit verschiebbarem Trenner.
- **Behoben:** Lange Zeilen im Editor wurden abgeschnitten statt horizontal scrollbar.

## 2.2.3 · 2026-12-10

- **Einstellungen:** Zugangsdaten sind jetzt eine Unterseite der Sandbox (Tools › Sandbox › Zugangsdaten).

## 2.2.2 · 2026-12-10

- **Behoben: OpenCode startete nicht** („Refusing to grant … overlaps protected nono state root“). OpenCodes eigene XDG-Ordner gehen jetzt nur an OpenCode, nicht mehr an nono selbst, das dort sonst seinen Zustand ablegt.

## 2.2.1 · 2026-12-10

- **Journal überarbeitet, wie in Hearth IDE:** Filter (Alle, Schritte, Entscheidungen, Offen), alles ein-/ausklappen, farbige Status und „aktuell“-Markierung. Ein Klick auf einen Eintrag öffnet eine Karte mit Begründung, verworfenen Alternativen und Antwort; Widerrufen geht direkt in der Karte („Widerrufen und dem Agenten sagen“). Ohne Einträge bittet ein Knopf den laufenden Agenten, seine Arbeit festzuhalten.
- **Behoben:** Mehrzeilige Schritte im Journal überlagerten die folgenden Zeilen.

## 2.2.0 · 2026-12-10

- **Tests aus dem Tests-Toolfenster starten:** „Tests ausführen“ startet den Test-Task des Projekts (Maven, Gradle, Go, npm-Skript `test`, make) in der Build-Sandbox – bei mehreren Projekten mit Auswahl. „Fehlgeschlagene Tests erneut ausführen“ startet bei Maven nur die fehlgeschlagenen Testklassen (`-Dtest=…`). Während des Laufs zeigt das Fenster einen Hinweis mit „Konsole zeigen“ und einen Stopp-Knopf; danach werden die Ergebnisse neu geladen.

## 2.1.0 · 2026-12-10

- **Code-Vervollständigung über Language Server** für Java (Eclipse JDT LS), JavaScript/TypeScript, Go (gopls), Rust (rust-analyzer) und YAML: Methoden, Felder und Typen wie in IntelliJ, mit Parametervorlagen (Tab springt zum nächsten Parameter), Javadoc/Doku im Popup und automatischen Imports. ⌃Leertaste erzwingt die Vorschläge. Server aus dem PATH werden genutzt; fehlende installiert HearthIDEA unter Einstellungen › Sprachen & Frameworks › Language Server per Knopfdruck in seinen eigenen Ordner (jdtls braucht Java 25+). YAML-Dateien bekommen Schemas aus dem SchemaStore (GitHub Actions, docker-compose, Kubernetes …).
- **Architektur-Diagramme zoomen und verschieben:** Ziehen oder Scrollen verschiebt, ⌘-Scrollen oder Pinch zoomt zum Mauszeiger, Doppelklick passt ein; Zoom-Leiste mit Prozentanzeige, 100 % und Einpassen, Tasten + − 0 1 und Pfeile.
- **Plugins-Einstellungen:** Suchfeld und Kategorie-Auswahl überlappen nicht mehr den Detailbereich.

## 2.0.0 · 2026-12-10

Erstes offizielles Release von HearthIDEA ADE 2.0.

- **Plugin-Marketplace** (Einstellungen › Plugins): Claude-Code-Plugins aus jeder `marketplace.json` – Git-Repository, GitHub `owner/repo` oder lokaler Ordner; der offizielle Anthropic-Marketplace ist vorbelegt. Vor der Installation zeigt HearthIDEA alles, was ein Plugin mitbringt: Slash-Commands, Subagents, Skills, Hooks, MCP- und LSP-Server samt ihrer Befehle und Hosts. Plugins liegen in HearthIDEAs eigenem Speicher (nie in `~/.claude`), laufen nur lesend in der Sandbox des Agenten und werden nach einer Änderung ihrer Dateien erst nach erneuter Freigabe wieder geladen. Vorerst für Claude Code.
- **Testpyramide im Tests-Toolfenster:** Unit-, Komponenten-, Integrations- und Systemtests werden aus den Quellen gezählt (Namen, Ordner, Playwright/Cypress, Imports) und als Pyramide mit Rollen-Achse dargestellt. Dazu eine Matrix Ebene × Zweck (Korrektheit, Performance, Zuverlässigkeit, Security, Usability), Testarten (Smoke, Akzeptanz, Contract, Snapshot, Property-based), ein Urteil über die Form (Pyramide, Sanduhr, Eistüte, Trophy …) mit konkreten Hinweisen und „Agent die Pyramide ausbalancieren lassen“. Eigene Konventionen in `.hearth/tests.json`; Testergebnisse lassen sich nach Ebene filtern.
- **Maven-Toolfenster** (rechts) wie in IntelliJ: Profile, Lifecycle, Plugins mit ihren Goals, Run-Konfigurationen, Abhängigkeiten und Module; Offline- und „Tests überspringen“-Modus sowie „Maven-Goal ausführen…“ mit Verlauf. Goals laufen in der Build-Sandbox.
- **Neues App-Icon**, das sich klar von Hearth IDE abhebt – auch auf der Website.
- **Go to Declaration:** `cart.total()` springt zur Klasse `Cart`, auch wenn die Variable kleingeschrieben ist; `this.`/`self.` bleiben in der aktuellen Datei.
- Mehr Tests für Sandbox, Suche und CI.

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
