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

## Windows (x64, Windows 10/11)

The same app, built from the same code: `hearthidea-windows-x64-setup.exe` from the release
(installs per user, no admin rights). Look and feel are identical; only what the OS dictates
differs: Windows window buttons instead of traffic lights, `Ctrl+` instead of `⌘` in shortcut labels.

The sandbox is `hearth-sandbox.exe` (taken over from Hearth IDE for Windows, `native/hearth-sandbox`):
agents, builds and hook commands run as a Windows **AppContainer** inside a job object. They can
write the project, their private profile below `%APPDATA%\Hearth\agents\<agent>` and the run folder,
read tool folders on your `PATH`; everything else in your profile (`.ssh`, other projects, browser
data) is denied, `.git\hooks` stays read-only. The grants are ACL entries that are removed when the
last process of a project ends (and on the next start after a crash).

Differences from macOS:

- No per-host network allowlist: the AppContainer gets the internet or nothing (a filtering proxy
  would need admin rights). The domain list in the settings applies on macOS only.
- No credential proxy: credentials are kept in the Windows Credential Manager and handed to the
  sandbox as environment variables, so agents can read them.
- Git (status, commit, fetch, push) runs on the host with hooks, fsmonitor and foreign helpers
  switched off, as in Hearth IDE for Windows: Git for Windows' transports and its credential manager
  do not work inside an AppContainer.
- Agents sign in once inside the sandbox (their private profile), not from the macOS Keychain.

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

On Windows: Node 22, Rust (MSVC) and the Visual Studio C++ Build Tools. `npm run tauri build`
first compiles `Vendor/hearth-sandbox/hearth-sandbox.exe` with the C# compiler that ships with
Windows (`scripts/build-sandbox-helper.cjs`) and produces the NSIS installer. The sandbox end-to-end
test changes ACLs on a test folder in your profile and is therefore opt-in:
`cargo test -p hearth-sandbox --test windows_sandbox -- --ignored`.

HIDE was called "HearthIDEA ADE" up to 2.10; repository, cask and download keep that name. It uses its own bundle identifier (`dev.hearth.ide2`) and therefore runs side by side
with the classic Hearth IDE. Project files (`.hearth/specs`, `.hearth/steering`, `.hearth/hooks`,
`.hearth/tasks.json`) are compatible with the classic Hearth IDE.
