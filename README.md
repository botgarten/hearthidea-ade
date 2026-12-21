# HIDE

HIDE (agentic development environment) is Hearth IDE rebuilt on Rust + Tauri 2 + React/TypeScript, with an IntelliJ (Islands) look and feel
modelled on OpenIDEA.

Website: https://botgarten.github.io/hearthidea-ade/

## Install (Apple Silicon, macOS 14+)

```bash
curl -fsSL https://github.com/botgarten/hearthidea-ade/releases/latest/download/install.sh | bash
```

or with Homebrew ([botgarten/homebrew-tap](https://github.com/botgarten/homebrew-tap)):

```bash
brew install --cask botgarten/tap/hearthidea-ade   # update: brew upgrade --cask hearthidea-ade
```

The cask follows new releases automatically (hourly). Until releases are notarized it clears
the quarantine flag after installing so that Gatekeeper lets the app start.

The script downloads the latest release, checks its SHA-256 and installs
"HIDE.app" into Applications. Run it again to update; the app also checks for updates
on start. Releases are cut with `scripts/release.sh vX.Y.Z` (GitHub Actions builds and publishes them).

## Layout

| Path | Contents |
|---|---|
| `crates/hearth-core` | errors, paths, shared settings |
| `crates/hearth-sandbox` | nono sandbox profiles and command wrapping |
| `crates/hearth-agents` | PTY host for agent sessions and terminals, status detection, journal, hooks |
| `crates/hearth-git` | git snapshot, diff, log, branches, stashes, operations |
| `crates/hearth-ci` | GitLab / GitHub pipelines, pull/merge requests |
| `crates/hearth-build` | build tool detection (Maven, Gradle, npm, Go, Make, `.hearth/tasks.json`), Maven project model and goals, runner, health probes |
| `crates/hearth-plugins` | agent plugin marketplace: `marketplace.json` catalogs, hardened fetch, capability consent, mounts into the sandbox |
| `crates/hearth-specs` | spec-driven development (requirements → design → tasks), analysis, prompts |
| `crates/hearth-search` | file/symbol index, text search, find usages, Mermaid scan, test & coverage reports, test pyramid |
| `src-tauri` | Tauri app, IPC commands, file watcher |
| `src` | React frontend: `workbench/` (title bar, stripes, islands, status bar), `features/` (tool windows), `ui/` (components, icons) |

## Views

- **Agents view** (default): the agent in the centre, sessions and specs on the left, files and editor on the right. Specs show their steps, whose turn it is and the agent working on them.
- **Classic view:** the IntelliJ layout with the editor in the centre.

Switch with the window icon in the title bar or ⌥⌘A. Each view keeps its own layout; the sides below are those of the classic view.

## Tool windows

- **Left:** Project ⌘1, Agents ⌘2, Commit ⌘0, Specs, Agent Hooks
- **Right:** Agent Chat ⌘⇧C, Journal, Architecture, Maven, Notifications
- **Bottom:** Run ⌘4, Services ⌘8, Git ⌘9 (Log, Branches, Stashes, PRs/MRs, Console), CI/CD, Terminal ⌥F12, Find ⌘3, Tests (pyramid, results, coverage)

Search Everywhere: double ⇧. Settings: ⌘, (Plugins: Settings › Plugins). Every tool window can be moved to another side.

Test levels follow naming and folder conventions; override them per project in `.hearth/tests.json` (`levels`, `purposes`, `ignore` with globs).

## Development

```sh
npm install
npm run tauri dev      # app with hot reload
npx tsc --noEmit       # typecheck
npx vitest run         # frontend tests
cargo test --workspace # backend tests
npm run tauri build    # .app / .dmg
```

HIDE was called "HearthIDEA ADE" up to 2.10; repository, cask and download keep that name. It uses its own bundle identifier (`dev.hearth.ide2`) and therefore runs side by side
with the classic Hearth IDE. Project files (`.hearth/specs`, `.hearth/steering`, `.hearth/hooks`,
`.hearth/tasks.json`) are compatible with the classic Hearth IDE.
