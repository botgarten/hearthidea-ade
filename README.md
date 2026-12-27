<p align="center">
  <img src="site/assets/hearth-icon.webp" alt="" width="112" height="112">
</p>

<h1 align="center">HIDE</h1>

<p align="center">
  <b>Your IntelliJ workflow. Agents kept in orbit.</b><br>
  An IntelliJ-style IDE where every coding agent works in a sandbox.
</p>

<p align="center">
  <a href="https://github.com/botgarten/hearthidea-ade/releases/latest"><b>Download</b></a>
  &nbsp;·&nbsp;
  <a href="https://botgarten.github.io/hearthidea-ade/">Website</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/botgarten/hearthidea-ade/wiki">Wiki</a>
  &nbsp;·&nbsp;
  <a href="CHANGELOG.en.md">Changelog</a>
  &nbsp;·&nbsp;
  <a href="#development">Development</a>
</p>

<p align="center">
  <a href="https://botgarten.github.io/hearthidea-ade/assets/promo.mp4"><img src="site/assets/promo.webp" width="960" alt="HIDE in under a minute: an agent gets a task and asks before it runs a command, the sandbox ring, Search Everywhere, the Java debugger, specs, the tool windows, the architecture diagram and the test pyramid. Click for the full-size video."></a>
</p>

HIDE (agentic development environment) puts Claude Code, Codex, GitHub Copilot CLI, OpenCode and
Gemini CLI next to an IDE that feels like IntelliJ. It brings no model of its own: you use the
agents and logins you already have. Built on Rust, Tauri 2 and React/TypeScript.

- **Sandboxed by default:** agents, builds and Git network calls run in a [nono](https://github.com/nolabs-ai/nono) sandbox. They can write to your project, but not read your SSH keys, cloud credentials or browser data.
- **Made for Java and Spring:** Maven, a real debugger, beans, endpoints and health of the running app.
- **Specs first:** from requirements to a pushed commit in seven steps, with your approval at the gates.
- **Check what was built:** diffs, test pyramid, coverage, architecture diagrams and the agent's journal.

## Install (Apple Silicon, macOS 14+)

```bash
curl -fsSL https://github.com/botgarten/hearthidea-ade/releases/latest/download/install.sh | bash
```

or with Homebrew ([botgarten/homebrew-tap](https://github.com/botgarten/homebrew-tap)):

```bash
brew install --cask botgarten/tap/hearthidea-ade   # update: brew upgrade --cask hearthidea-ade
```

A [Windows preview](https://github.com/botgarten/hearthidea-ade/releases) (x64) is published as a pre-release.

The cask follows new releases automatically (hourly). Until releases are notarized it clears
the quarantine flag after installing so that Gatekeeper lets the app start.

The script downloads the latest release, checks its SHA-256 and installs
"HIDE.app" into Applications. Run it again to update; the app also checks for updates
on start. Releases are cut with `scripts/release.sh vX.Y.Z` (GitHub Actions builds and publishes them).

## Screenshots

| | |
|---|---|
| ![Agents view with chat, sessions and editor](site/assets/app-en.webp) | ![A spec with its seven steps, waiting for review](site/assets/specs-en.webp) |
| **Agents view:** chat, sessions and editor in one window | **Specs:** where it stands and whose turn it is |
| ![Debugger paused at a breakpoint](site/assets/debug-en.webp) | ![Spring tool window with the beans of the running app](site/assets/spring-en.webp) |
| **Debugger:** threads, frames and variables | **Spring:** beans, endpoints, health and environment |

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

## Development

```sh
npm install
npm run tauri dev      # app with hot reload
npx tsc --noEmit       # typecheck
npx vitest run         # frontend tests
cargo test --workspace # backend tests
npm run tauri build    # .app / .dmg
```

`scripts/make-promo.sh` makes the promo video: it operates the app in demo mode (`scripts/promo/capture.mjs`) and renders the recording with `scripts/promo/promo.html`.

HIDE was called "HearthIDEA ADE" up to 2.10; repository, cask and download keep that name. It uses its own bundle identifier (`dev.hearth.ide2`) and therefore runs side by side
with the classic Hearth IDE. Project files (`.hearth/specs`, `.hearth/steering`, `.hearth/hooks`,
`.hearth/tasks.json`) are compatible with the classic Hearth IDE.

## License

[MIT](LICENSE). Third-party components: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

<sub>The look and feel is modelled on [OpenIDEA](https://github.com/l0ng-ai/openidea). Not affiliated with JetBrains; IntelliJ IDEA is a trademark of JetBrains s.r.o.</sub>
