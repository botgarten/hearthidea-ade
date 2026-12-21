# Architecture

HIDE is a desktop app built on **Tauri 2**: a React/TypeScript frontend in a webview, and a Rust backend split into domain crates (`crates/hearth-*`). `src-tauri` is only glue: it owns the app state, exposes the crates as IPC commands and forwards their events to the UI. Agents, builds, Git and language servers run as child processes, most of them inside a **nono** sandbox (Seatbelt on macOS).

## 1. System overview

```mermaid
flowchart LR
    subgraph UI["Frontend (webview) — src/"]
        direction TB
        WB["workbench/<br/>title bar, stripes, islands"]
        FT["features/<br/>tool windows, editor"]
        LIB["lib/<br/>ipc.ts, store.ts, i18n"]
        WB --> FT --> LIB
    end

    subgraph TAURI["src-tauri (glue)"]
        direction TB
        CMD["commands/*<br/>IPC handlers"]
        ST["AppState<br/>AgentHost, BuildRunner,<br/>Lsp, Debugger, caches"]
        WATCH["watch.rs<br/>file watcher"]
        MENU["menu.rs<br/>native menu"]
        CMD --> ST
    end

    subgraph CRATES["Domain crates — crates/"]
        direction TB
        C1["hearth-agents<br/>hearth-build<br/>hearth-git<br/>hearth-ci"]
        C2["hearth-lsp<br/>hearth-debug<br/>hearth-docker"]
        C3["hearth-search<br/>hearth-specs<br/>hearth-plugins"]
        SB["hearth-sandbox"]
        CORE["hearth-core"]
    end

    subgraph EXT["Outside the app"]
        NONO["nono sandbox<br/>(bundled helper)"]
        PROC["agent CLIs, build tools,<br/>git, language servers"]
        NET["GitHub / GitLab APIs"]
        ENG["Docker / Lima / Colima<br/>OrbStack"]
        FS[("Project files,<br/>~/Library/Application Support/Hearth")]
    end

    LIB -- "invoke(cmd, args)" --> CMD
    CMD -- "emit: host, build,<br/>lsp, debug, fs, menu" --> LIB
    ST --> CRATES
    WATCH -- "emit fs events" --> LIB
    MENU -- "emit menu id" --> LIB
    SB --> NONO --> PROC
    C1 --> SB
    C1 --> NET
    C2 --> PROC
    C2 --> ENG
    CRATES --> FS
```

## 2. Crate dependencies

Arrows point from a crate to the crates it depends on (workspace-internal dependencies only). `hearth-search` and `hearth-core` have none; `hearth-search` is fully independent.

```mermaid
flowchart TD
    APP["src-tauri<br/>(Tauri app)"]

    AGENTS[hearth-agents]
    BUILD[hearth-build]
    CI[hearth-ci]
    GIT[hearth-git]
    PLUG[hearth-plugins]
    SBX[hearth-sandbox]
    LSP[hearth-lsp]
    DBG[hearth-debug]
    DOCK[hearth-docker]
    SPECS[hearth-specs]
    SRCH[hearth-search]
    CORE[hearth-core]

    APP --> AGENTS & BUILD & CI & GIT & PLUG & LSP & DBG & DOCK & SPECS & SRCH & SBX & CORE

    AGENTS --> SBX
    AGENTS --> PLUG
    BUILD --> SBX
    CI --> SBX
    CI --> GIT
    GIT --> SBX
    PLUG --> SBX
    DBG --> LSP

    AGENTS & BUILD & CI & GIT & PLUG & SBX & LSP & DBG & DOCK & SPECS --> CORE
```

| Crate | Responsibility |
|---|---|
| `hearth-core` | Errors (`HearthError`), data paths, shared settings, env resolution (login-shell `PATH`/`JAVA_HOME`), text helpers |
| `hearth-sandbox` | Agent kinds, `SandboxPolicy` → nono profile, per-agent config homes, keychain, status hooks, builds the `Launch` (executable, args, env, cwd) |
| `hearth-agents` | PTY host for agent sessions and terminals, status detection (hooks, notify, OSC 7501, bell), journal, agent hooks, session persistence; Agent Client Protocol client for chat sessions (`acp.rs`, `chat.rs`, Claude Code via `claude_sdk.rs`) and GitHub Copilot CLI settings (`copilot_config.rs`) |
| `hearth-git` | Hardened host Git (read-only, `sandbox-exec`, no network) and sandboxed Git ops (fetch, pull, commit, clone) |
| `hearth-ci` | GitLab/GitHub pipelines and pull/merge requests; remote detection via `hearth-git` |
| `hearth-build` | Build tool detection (Maven, Gradle, npm, Go, Make, `.hearth/tasks.json`), Maven model, sandboxed runner, service health probes |
| `hearth-plugins` | Plugin marketplace: catalogs, hardened fetch, capability consent, installation store |
| `hearth-specs` | Spec-driven development (requirements → design → tasks), analysis, prompts |
| `hearth-search` | File/symbol index, text search, find usages, Mermaid scan, test & coverage reports, test pyramid |
| `hearth-lsp` | One language server per project and language (stdio JSON-RPC client) |
| `hearth-debug` | Debug Adapter Protocol sessions (Java: java-debug inside jdtls, JDWP) |
| `hearth-docker` | Container engine discovery and control for the Services window |

## 3. Frontend structure

```mermaid
flowchart TD
    MAIN["main.tsx → App.tsx<br/>ErrorBoundary"] --> WBN["workbench/Workbench.tsx"]
    MAIN --> WEL["features/welcome"]
    WBN --> REG["registry.tsx<br/>tool window id → component"]
    WBN --> TW["ToolWindow.tsx<br/>left / right / bottom stripes"]
    WBN --> ED["features/editor<br/>EditorArea, CodeMirror, lsp.ts"]
    REG --> FEATS["features/*<br/>project, agents, vcs, ci, run, services,<br/>specs, tests, find, debug, maven, spring,<br/>journal, hooks, architecture, terminal, …"]
    ED --> TABS["tabs: file · agent · diff · spec · cr"]

    FEATS & ED --> STORE["lib/store.ts<br/>global store (useSyncExternalStore),<br/>persisted per key in localStorage"]
    FEATS & ED --> IPC["lib/ipc.ts<br/>call() / on()"]
    IPC -- "Tauri invoke / listen" --> BE[(Rust backend)]
    IPC -. "dev in browser" .-> MOCK["lib/mock.ts"]
```

`ipc.ts` wraps every Tauri command in a typed function and rethrows backend errors (`{kind, message}`) as `HearthError`. Outside Tauri it falls back to `mock.ts` in dev builds only.

## 4. Data flows

### 4.1 Command / event pattern

The general shape of all features: the UI calls a command, long-running work reports back through events.

```mermaid
sequenceDiagram
    participant UI as React feature
    participant IPC as lib/ipc.ts
    participant CMD as src-tauri commands
    participant CR as hearth-* crate
    UI->>IPC: call("cmd", args)
    IPC->>CMD: invoke
    CMD->>CR: domain call (async command)
    CR-->>CMD: HearthResult<T>
    CMD-->>IPC: T or {kind, message}
    IPC-->>UI: T or HearthError
    CR-)CMD: event via sink/closure
    CMD-)IPC: app.emit("host" | "build" | "lsp" | "debug")
    IPC-)UI: on(event, handler)
```

### 4.2 Starting an agent session (sandboxed)

```mermaid
sequenceDiagram
    participant UI as AgentsView / AgentTab
    participant H as AgentHost (hearth-agents)
    participant S as hearth-sandbox
    participant N as nono
    participant A as Agent CLI (in PTY)
    participant J as Journal / hooks

    UI->>H: start(agent kind, project, options)
    H->>S: AgentLaunchRequest
    S->>S: SandboxPolicy → nono profile<br/>prepare AgentHome, status hooks,<br/>journal support, plugin mounts
    S-->>H: Launch (executable, args, env, cwd)
    H->>N: spawn via portable-pty
    N->>A: run inside Seatbelt sandbox
    loop while running
        A-->>H: PTY output
        H->>H: OSC 7501 / bell scan,<br/>status from hooks, notify or heuristics
        H-)UI: HostEvent (output, status, journal)
        UI->>H: write input / resize
        H->>A: PTY input
    end
    A->>J: hearth-journal lines (steps, decisions, questions)
    J-->>H: tailed and sanitized
    H-)UI: journal tree updates
    H->>H: on turn end: run matching agent hooks
    H->>H: save sessions (restart_running on next launch)
```

### 4.2a Chat sessions (experimental, Agent Client Protocol)

A session can run as a **native chat** instead of a terminal: GitHub Copilot CLI (`copilot --acp`), Claude Code and Codex, see `AgentKind::supports_chat`. The agent starts in the same nono sandbox, but with pipes instead of a PTY. Copilot talks JSON-RPC 2.0, one message per line. Claude Code has no ACP: it runs in print mode with the Agent SDK's stream-json protocol (`--input-format stream-json --output-format stream-json --permission-prompt-tool stdio`), and `claude_sdk.rs` translates it to ACP inside `acp::Connection`, so the host and the UI treat both alike. Claude's conversation is chosen on the command line (`--session-id`, `--resume`), its approvals arrive as `can_use_tool` control requests, its settings change through control requests (`set_permission_mode`, `set_model`, `apply_flag_settings`), and its status hooks are ignored in chat mode.

Codex runs as `codex app-server` (JSON-RPC with threads, turns and items), translated by `codex_app.rs`; both bridges implement `acp::Adapter`. `session/load` becomes `thread/resume` (same thread IDs as the terminal; a thread exists on disk only after its first turn, see `can_resume`), steering `turn/steer`. Codex' own Seatbelt sandbox can't be nested in nono, so it is told an external sandbox is in place (`externalSandbox`); without nono it keeps `workspace-write`. The modes map to its approval policy: Ask and Accept edits are `untrusted` (Accept edits: the bridge accepts file changes inside the project itself), Auto is `never`. Plain `hearth-journal` calls are accepted without a card. `codex_app_tests.rs` has two ignored tests against the real CLI.

```mermaid
sequenceDiagram
    participant UI as ChatPanel (webview)
    participant H as AgentHost (hearth-agents)
    participant A as copilot --acp (in nono)

    H->>A: initialize (interactive client, no fs/terminal capabilities)
    H->>A: session/load (resume) or session/new
    A-->>H: configOptions (mode, model, effort …), available commands
    UI->>H: agent_chat_send
    H->>A: session/prompt (or _session/steering while a turn runs)
    A-->>H: session/update (message chunks, tool calls, diffs, plan)
    H-->>UI: host event chatItem / chatMeta
    A->>H: session/request_permission
    H-->>UI: approval card, status "needs input"
    UI->>H: agent_chat_permission
    H->>A: selected option
    A-->>H: prompt result (stopReason) → status "done", hooks fire
```

- `acp.rs` is the transport (with `claude_sdk.rs` for Claude Code), `chat.rs` turns `session/update` into the items the UI shows; the conversation is saved in the run folder (`chat.json`).
- The agent reads, writes and runs commands itself inside the sandbox: Hearth offers no `fs/*` or `terminal/*` methods.
- Each session can switch between chat and terminal; the session ID carries over (`session/load` ⇄ `--session-id`).
- The Copilot settings page runs `copilot config` (list, set, `--rm`) and `copilot help config` in the sandbox.

### 4.3 Build, run and services

```mermaid
flowchart LR
    RV["RunView / Run widget"] -->|"detect tasks"| DET["hearth-build<br/>detector, maven"]
    DET --> TASKS["Maven · Gradle · npm ·<br/>Go · Make · .hearth/tasks.json"]
    RV -->|"run / stop"| RUN["BuildRunner"]
    RUN -->|"CommandRequest<br/>(SandboxPurpose::Build)"| SBX["hearth-sandbox → nono"]
    SBX --> PROC["build / service process"]
    PROC -- "stdout/stderr" --> RUN
    RUN -- "emit 'build'" --> CON["Console"]
    RUN -- "health probe on local port" --> PROC
    ENV["hearth-core env<br/>login-shell JAVA_HOME"] --> SBX
```

### 4.4 Git and CI

```mermaid
flowchart TD
    UI["Commit / Git / CI views"] --> CMD["commands/git.rs · ci.rs"]
    CMD -->|"snapshot, diff, log,<br/>stage, branches"| HOST["hearth-git::host<br/>sandbox-exec, no network,<br/>only Apple's git"]
    CMD -->|"commit, fetch, pull, clone"| OPS["hearth-git::ops<br/>nono sandbox"]
    CMD --> CI["hearth-ci"]
    CI -->|"remote URL"| HOST
    CI -->|"REST (reqwest)"| API["GitHub / GitLab"]
    API --> CI -->|"pipelines, PRs/MRs"| UI
```

### 4.5 Editor, language servers and debugging

```mermaid
flowchart LR
    ED["CodeEditor<br/>(CodeMirror)"] -->|"open file of language X"| LSPC["commands/lsp.rs"]
    LSPC --> LSP["hearth-lsp::Lsp<br/>one server per project+language"]
    LSP <-->|"stdio JSON-RPC"| SRV["language server<br/>(e.g. jdtls)"]
    LSP -- "emit 'lsp'" --> ED
    ED -->|"breakpoints, step"| DBGC["commands/debug.rs"]
    DBGC --> DBG["hearth-debug::Debugger"]
    DBG -->|"DAP via LSP client transport"| SRV
    SRV -->|"java-debug, JDWP"| JVM["JVM"]
    DBG -- "emit 'debug'" --> ED
```

### 4.6 Project files, search and file watching

```mermaid
flowchart LR
    FS[("Project folder")] -->|"notify events"| W["watch.rs<br/>debounce, drop noise<br/>(.git/objects, target, node_modules…)"]
    W -->|"invalidate(root)"| ST["AppState caches<br/>file index 60 s · symbols 120 s"]
    W -- "emit changed paths" --> UI["Project tree, open editors,<br/>Git status"]
    SE["Search Everywhere / Find"] --> CMD["commands/search.rs"]
    CMD --> ST
    ST -->|"cache miss"| SRCH["hearth-search<br/>index_files, symbols,<br/>text search, usages"]
    SRCH --> FS
    CMD --> RPT["Tests / Architecture views:<br/>reports, pyramid, Mermaid scan"]
    RPT --> SRCH
```

### 4.7 Plugins

```mermaid
flowchart LR
    MP["marketplace.json<br/>(Git repo or folder)"] -->|"hardened fetch"| STG["staging/&lt;id&gt;"]
    STG -->|"capabilities shown,<br/>user consents"| INST["installed/&lt;marketplace&gt;/&lt;plugin&gt;"]
    INST --> STATE["plugins/state.json<br/>(consented fingerprint)"]
    STATE -->|"enabled per agent"| SBX["hearth-sandbox<br/>mounts into the agent's sandbox"]
    SBX --> AG["agent session"]
```

## 5. Cross-cutting concerns

- **Sandboxing.** Everything that executes project code or an agent goes through `hearth-sandbox` (nono profile per run). Read-only Git queries use a separate hardened `sandbox-exec` path with no network. The nono binary is pinned and checksummed (`scripts/fetch-nono.sh`) and bundled into `Contents/Helpers/nono`.
- **Persistence.** Application data lives under `~/Library/Application Support/Hearth` (shared with Hearth 1.x, see `hearth-core::paths`): sessions, agent homes, settings, plugin state. Project-level config lives in `.hearth/` (e.g. `tasks.json`, `tests.json`). UI state persists in `localStorage`.
- **Errors.** `HearthError { kind, message }` is serialised across IPC and surfaces in the UI as `HearthError`.
- **Shutdown.** On window destroy, `AppState` stops debug sessions, builds and language servers and saves agent sessions; on start, `AgentHost::restart_running` resumes sessions that were running.
- **i18n and theming.** `lib/i18n*.ts` (English/German), `lib/themes.ts` and `styles/*` (design tokens, IntelliJ Islands look).

## 6. Build and release

```mermaid
flowchart LR
    DEV["push / PR"] --> CI["ci.yml<br/>tsc, vitest, cargo test,<br/>build app bundle"]
    TAG["scripts/release.sh vX.Y.Z<br/>→ tag"] --> CI
    CI -->|"tag"| REL["GitHub release<br/>+ install.sh"]
    NONO["fetch-nono.sh"] --> CI
    SITE["site/ changes"] --> PAGES["pages.yml<br/>project website"]
    REL --> USER["install.sh · Homebrew cask ·<br/>in-app update check"]
```
