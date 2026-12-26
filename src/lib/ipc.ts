// Typed wrappers around the Tauri commands (src-tauri/src/commands). Errors arrive as
// `{kind, message}` and are rethrown as `HearthError`.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export class HearthError extends Error {
  constructor(public kind: string, message: string) {
    super(message);
  }
}

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri) {
    if (import.meta.env.DEV) {
      const m = await import("./mock");
      if (m.mockEnabled) return (await m.mockCall(cmd, args)) as T;
    }
    throw new HearthError("invalid", "HIDE runs inside its app window (npm run app:dev).");
  }
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    if (e && typeof e === "object" && "message" in e) {
      const err = e as { kind?: string; message: string };
      throw new HearthError(err.kind ?? "invalid", String(err.message));
    }
    throw new HearthError("invalid", String(e));
  }
}

export function on<T>(event: string, handler: (payload: T) => void): () => void {
  if (!inTauri) {
    if (!import.meta.env.DEV) return () => {};
    let off = () => {};
    import("./mock").then((m) => { if (m.mockEnabled) off = m.mockOn(event, handler as (p: unknown) => void); });
    return () => off();
  }
  let un: UnlistenFn | undefined;
  let stopped = false;
  listen<T>(event, (e) => handler(e.payload)).then((u) => (stopped ? u() : (un = u)));
  return () => {
    stopped = true;
    un?.();
  };
}

// ---------- Types (mirror the Rust serde shapes) ----------

// ---------- Containers (Services tool window) ----------

export interface ContainerEngine { id: string; name: string; kind: "docker" | "lima"; running: boolean; detail: string; canStart: boolean }
export interface ContainerEngines { engines: ContainerEngine[]; limaInstalled: boolean }
export interface ContainerInfo {
  id: string; name: string; image: string; state: string; status: string; ports: string;
  hostPorts: number[]; created: string; command: string; compose?: string | null;
}
export interface ContainerSpec { image: string; name: string; ports: string[]; env: string[]; volumes: string[]; command: string[]; restart: boolean; start: boolean }
export type ContainerAction = "start" | "stop" | "restart" | "remove";

export type AgentKind = "claude" | "codex" | "copilot" | "opencode" | "gemini" | "shell";
export type AgentStatus = "running" | "needsInput" | "blocked" | "done" | "idle" | "inactive";

export interface AgentInfo {
  kind: AgentKind;
  displayName: string;
  executable: string;
  installHint: string;
  loginHint: string;
  canLogin: boolean;
  statusSource: string;
  modelChoices: string[];
  effortChoices: string[];
  /** Can run as a native chat (Agent Client Protocol) instead of in a terminal. */
  chat: boolean;
  installed: boolean;
  path?: string | null;
}

export interface LaunchOptions {
  model?: string;
  effort?: string;
}

export interface TurnClock {
  statusSince: number;
  turnStarted?: number | null;
  lastTurnMs?: number | null;
}

export interface RunView {
  id: string;
  kind: AgentKind;
  kindName: string;
  directory: string;
  folderName: string;
  purpose: "session" | "login";
  title: string;
  status: AgentStatus;
  clock: TurnClock;
  progress?: number | null;
  detail?: string | null;
  sessionId?: string | null;
  options: LaunchOptions;
  created: number;
  updated: number;
  isRunning: boolean;
  exitCode?: number | null;
  error?: string | null;
  restartPending: boolean;
  sandboxed: boolean;
  /** Shown as native chat instead of a terminal (experimental). */
  chat?: boolean;
  chatCapable?: boolean;
  [k: string]: unknown;
}

// ---------- Chat sessions (Agent Client Protocol, crates/hearth-agents/src/chat.rs) ----------

export interface ChatDiff { path: string; oldText?: string | null; newText: string }
export interface PlanEntry { content: string; status: string; priority: string }
export interface PermissionOption { optionId: string; name: string; kind: "allow_once" | "allow_always" | "reject_once" | "reject_always" | string }
export type ChatItem =
  | { type: "user"; id: string; text: string; at: number; steered: boolean; checkpoint?: string | null; images?: number }
  | { type: "agent"; id: string; text: string; at: number }
  | { type: "thought"; id: string; text: string }
  | { type: "tool"; id: string; callId: string; title: string; kind: string; status: string; locations: string[]; output: string; diffs: ChatDiff[] }
  | { type: "plan"; id: string; entries: PlanEntry[] }
  | { type: "permission"; id: string; title: string; callId?: string | null; options: PermissionOption[]; choice?: string | null }
  | { type: "question"; id: string; message: string; schema: JsonSchema; answer?: string | null }
  | { type: "notice"; id: string; level: "info" | "warning" | "error"; text: string };
export interface JsonSchema { type?: string; title?: string; description?: string; properties?: Record<string, JsonSchema>; required?: string[]; enum?: string[]; oneOf?: { const: string; title?: string }[]; default?: unknown; [k: string]: unknown }
export interface ConfigChoice { value: string; name: string; description?: string; badge?: string; group?: string }
export interface ConfigOption { id: string; name: string; description?: string; category?: string; current: string; choices: ConfigChoice[]; legacy?: string }
export interface ChatCommand { name: string; description: string; hint?: string }
export interface ChatMeta {
  options: ConfigOption[];
  commands: ChatCommand[];
  agent?: string | null;
  busy: boolean;
  connected: boolean;
  steering: boolean;
  images?: boolean;
  needsLogin: boolean;
  usage?: { used?: number; size?: number; [k: string]: unknown } | null;
}
export interface ChatImage { mimeType: string; data: string }
export interface Checkpoint { id: string; at: number; title: string }
export interface Restored { undo: string; restored: number; deleted: number }
export interface Worktree { path: string; repo: string; branch: string; base: string; admin: string }
export interface BlameLine { line: number; hash: string; author: string; time: number; summary: string }
export type LspQuery =
  | { type: "definition" | "hover"; line: number; character: number }
  | { type: "rename"; line: number; character: number; newName: string }
  | { type: "format"; tabSize: number };
export interface ChatView { items: ChatItem[]; meta: ChatMeta }

export type CopilotScope = "user" | "repo" | "local";
export interface CopilotSettingHelp { key: string; description: string; values: string[] }

export type HostEvent =
  | { type: "runs"; runs: RunView[] }
  | { type: "output"; id: string; data: string }
  | { type: "attention"; id: string; title: string; status: AgentStatus; detail?: string | null }
  | { type: "filesChanged"; id: string; directory: string }
  | { type: "journal"; id: string }
  | { type: "terminalExit"; id: string; code?: number | null }
  | { type: "hookActivity"; activity: HookActivity[] }
  | { type: "chatItem"; id: string; item: ChatItem }
  | { type: "chatMeta"; id: string; meta: ChatMeta }
  | { type: "chatReset"; id: string };

export interface HookActivity {
  id: string;
  root: string;
  hook: string;
  detail: string;
  outcome: string;
  at: number;
}

export interface JournalNode {
  id: string;
  kind: "step" | "decision" | "question";
  parent?: string | null;
  title: string;
  status: "planned" | "running" | "done" | "blocked" | "open" | "answered";
  why?: string | null;
  rejected: string[];
  answer?: string | null;
  revoked?: { reason: string; replacedBy?: string | null } | null;
  order: number;
  path: string;
  openBelow: number;
  children: JournalNode[];
}

export interface FileChange {
  path: string;
  code: string;
  added: number;
  removed: number;
  staged: boolean;
  unstaged: boolean;
  conflict: boolean;
  marker: string;
}

export interface Snapshot {
  isRepo: boolean;
  root: string;
  branch: string;
  upstream?: string | null;
  ahead: number;
  behind: number;
  changes: FileChange[];
  recentCommits: string[];
  merging: boolean;
  /** First line of the message Git prepared for the merge commit. */
  mergeMessage?: string | null;
  stashes: { index: number; subject: string }[];
  remoteUrl?: string | null;
}

export interface Branch {
  name: string;
  isRemote: boolean;
  isCurrent: boolean;
  upstream?: string | null;
  track?: string | null;
  subject: string;
  date: string;
}

export interface Commit {
  hash: string;
  subject: string;
  author: string;
  date: string;
  refs: string;
}

export type GitOperation =
  | { op: "fetch" }
  | { op: "fetchUpstream" }
  | { op: "fastForward" }
  | { op: "commit"; message: string; amend: boolean }
  | { op: "merge"; branch: string }
  | { op: "mergeAbort" }
  | { op: "stash"; message: string; includeUntracked?: boolean }
  | { op: "stashApply"; index: number }
  | { op: "stashPop"; index: number }
  | { op: "stashDrop"; index: number }
  | { op: "push"; branch: string; setUpstream: boolean };

export type Tool = "Maven" | "Gradle" | "Node" | "Go" | "Make" | "Custom";
export interface BuildTask {
  id: string;
  tool: Tool;
  project: string;
  title: string;
  kind: "task" | "service";
  argv: string[];
  script?: string | null;
  port?: number | null;
  healthPath?: string | null;
  acceptsProfile: boolean;
  /** Can run with the Java debugger attached. */
  debuggable?: boolean;
}
export interface MavenPlugin {
  groupId: string;
  artifactId: string;
  version?: string | null;
  prefix: string;
  goals: string[];
  implicit: boolean;
}
export interface MavenDependency {
  groupId: string;
  artifactId: string;
  version?: string | null;
  scope: string;
  optional: boolean;
}
export interface MavenProject {
  path: string;
  name: string;
  groupId: string;
  artifactId: string;
  version: string;
  packaging: string;
  plugins: MavenPlugin[];
  dependencies: MavenDependency[];
  profiles: string[];
  modules: MavenProject[];
}

export interface UpdateInfo {
  current: string;
  latest?: string | null;
  available: boolean;
  download: string;
  /** Installed via the Homebrew cask: update with `brew upgrade`. */
  homebrew: boolean;
}
export const BREW_UPGRADE = "brew upgrade --cask hearthidea-ade";

export interface BuildProject {
  path: string;
  name: string;
  tools: Tool[];
  tasks: BuildTask[];
  profiles: string[];
}
export type RunState = { state: "running" } | { state: "succeeded" } | { state: "failed"; detail: string } | { state: "stopped" };
export interface BuildRunView {
  id: string;
  root: string;
  task: BuildTask;
  command: string;
  state: RunState;
  started: number;
  finished?: number | null;
  port?: number | null;
  health?: number | null;
  note?: string | null;
  sandboxed: boolean;
  debugPort?: number | null;
}
export type BuildEvent = { type: "runs"; runs: BuildRunView[] } | { type: "output"; id: string; text: string };

/** Spring Tools' index of one Java project (beans with injection points and request mappings). */
export interface SpringProjectIndex { name: string; uri: string; indexed: boolean; beans: SpringIndexBean[] | null }
export interface LspRange { start: { line: number; character: number }; end: { line: number; character: number } }
export interface LspLocation { uri: string; range: LspRange }
export interface SpringAnnotation { annotationType: string; isMetaAnnotation?: boolean; attributes?: Record<string, unknown> }
export interface SpringIndexElement {
  children?: SpringIndexElement[];
  // request mappings (WebEndpointIndexElement)
  path?: string; httpMethods?: string[]; contentTypes?: string[]; acceptTypes?: string[]; symbolLabel?: string; range?: LspRange; methodSignature?: string;
}
export interface SpringIndexBean extends SpringIndexElement {
  name: string; type: string; location: LspLocation; isConfiguration?: boolean; isInterface?: boolean;
  injectionPoints?: { name: string; type: string; location: LspLocation; annotations?: SpringAnnotation[] }[];
  supertypes?: string[]; annotations?: SpringAnnotation[];
}

export type ActuatorEndpoint = "health" | "info" | "beans" | "mappings" | "env";
export type ActuatorReply<T> =
  | { status: "ok"; data: T; url: string }
  | { status: "notRunning"; url: string }
  | { status: "missing"; url: string; actuator: boolean; code: number };

export interface SearchItem {
  scope: "files" | "symbols" | "text";
  title: string;
  subtitle: string;
  path: string;
  line?: number | null;
  kind?: string | null;
  score: number;
}
export interface TextHit {
  path: string;
  line: number;
  column: number;
  length: number;
  preview: string;
}
export type UsageKind = "definition" | "code" | "importLine" | "comment";
export interface Usage {
  path: string;
  line: number;
  column: number;
  length: number;
  preview: string;
  kind: UsageKind;
  container?: string | null;
}
export interface UsageResult {
  usages: Usage[];
  scannedFiles: number;
  truncated: boolean;
}
export interface SymbolLocation {
  path: string;
  line: number;
  preview: string;
}
export interface TestCase {
  id: string;
  suite: string;
  className: string;
  name: string;
  time: number;
  outcome: "passed" | "failed" | "error" | "skipped";
  message?: string | null;
  details?: string | null;
  level: TestLevel;
}
export type TestLevel = "unit" | "component" | "integration" | "system";
export type TestPurpose = "functional" | "performance" | "reliability" | "security" | "usability";
export type TestKind = "smoke" | "acceptance" | "contract" | "snapshot" | "property";
export interface TestFile { path: string; level: TestLevel; purpose: TestPurpose; kinds: TestKind[]; tests: number; reason: string }
export interface LevelStats { level: TestLevel; files: number; tests: number; reported: number; failed: number; skipped: number; time: number }
export type PyramidShape = "empty" | "pyramid" | "unitOnly" | "hourglass" | "trophy" | "iceCreamCone";
export type PyramidHint =
  | { code: "noUnit" | "noIntegration" | "noSystem" | "topHeavy" | "onlyFunctional" }
  | { code: "notRun"; level: TestLevel }
  | { code: "failing"; level: TestLevel; count: number };
export interface TestPyramid {
  levels: LevelStats[];
  matrix: { level: TestLevel; purpose: TestPurpose; files: number; tests: number }[];
  kinds: { kind: TestKind; files: number; tests: number }[];
  shape: PyramidShape; hints: PyramidHint[]; configured: boolean;
}
export interface TestReport {
  suites: { id: string; name: string; file: string; cases: TestCase[]; failed: number; level: TestLevel }[];
  coverage: { source: string; covered: number; total: number }[];
  newest?: number | null;
  files?: TestFile[];
  pyramid?: TestPyramid | null;
}
export interface MermaidDiagram {
  id: string;
  file: string;
  index: number;
  title: string;
  source: string;
  line: number;
  kind: string;
}

export type SpecPhase = "requirements" | "design" | "tasks";
export type DocStatus = "missing" | "draft" | "approved" | "changed";
export interface SpecTask {
  id: string;
  title: string;
  done: boolean;
  depth: number;
  line: number;
  details: string[];
  requirements: string[];
}
export interface SpecFinding {
  id: string;
  severity: "issue" | "hint";
  phase: SpecPhase;
  message: string;
  fix?: string | null;
  answerQuestions: boolean;
}
export interface SpecView {
  id: string;
  slug: string;
  name: string;
  record: { name: string; idea: string; created: string; kind: "feature" | "bugfix" | "refactor"; guided: boolean; checks: Record<string, number[]>; approved: Record<string, string>; issue?: SpecIssue | null; iteration: number };
  documents: Partial<Record<SpecPhase, string>>;
  status: Record<SpecPhase, DocStatus>;
  tasks: SpecTask[];
  currentPhase?: SpecPhase | null;
  complete: boolean;
  findings: SpecFinding[];
  traces: { criterion: { id: string; text: string; ears: boolean }; tasks: string[]; state: "uncovered" | "planned" | "partial" | "done" }[];
  checklists: Record<SpecPhase, string[]>;
  /** The seven KissSDD steps, for guided specs. */
  kiss?: KissView | null;
}
export interface SpecIssue { number: number; title: string; url: string }
export interface Issue { number: number; title: string; body: string; url: string }
export type KissStep = "functional" | "technical" | "plan" | "review" | "implement" | "final" | "complete";
export type StepState = "blocked" | "todo" | "draft" | "done" | "changed";
export type ReviewKind = "plan" | "code";
export interface SpecReview { path: string; text: string; verdict?: "approve" | "changes" | null; stale: boolean }
export interface KissView {
  steps: { step: KissStep; state: StepState }[];
  current?: KissStep | null;
  techPath: string;
  tech?: string | null;
  planReview?: SpecReview | null;
  codeReview?: SpecReview | null;
  iteration: number;
  complete: boolean;
}
export type SpecAction =
  | { action: "requirements"; clarify: boolean }
  | { action: "fix"; finding: string; phase: SpecPhase }
  | { action: "answerQuestions" }
  | { action: "design" }
  | { action: "tasks" }
  | { action: "revise"; phase: SpecPhase; feedback: string }
  | { action: "run"; task: string }
  | { action: "runRemaining" }
  | { action: "verify" }
  | { action: "steering" }
  | { action: "technical" }
  | { action: "reviseTechnical"; feedback: string }
  | { action: "plan" }
  | { action: "review"; kind: ReviewKind }
  | { action: "fixReview"; kind: ReviewKind }
  | { action: "implement" };

export type HookTrigger = "FileSave" | "FileCreate" | "FileDelete" | "Stop" | "Manual";
export interface AgentHook {
  file: string;
  index: number;
  id: string;
  name: string;
  description?: string | null;
  enabled: boolean;
  trigger?: HookTrigger | null;
  rawTrigger: string;
  matcher?: string | null;
  action: { type: "agent"; prompt: string } | { type: "command"; command: string; timeout?: number | null } | { type: "unsupported"; raw: string };
  supported: boolean;
  trusted: boolean;
}
export interface HookSet {
  hooks: AgentHook[];
  problems: { file: string; message: string }[];
  hashes: Record<string, string>;
}

export interface Jdk {
  home: string;
  version: string;
  name: string;
}

/** What a shared settings file would add to the current settings. */
export interface SettingsImport {
  domains: string[];
  ports: number[];
  folders: { path: string; write: boolean }[];
  preferences: Record<string, unknown>;
  rejected: { entry: string; reason: string }[];
}

export interface SandboxSettings {
  enabled: boolean;
  domains: string[];
  ports: number[];
  folders: { path: string; write: boolean }[];
  projects: { root: string; folders: { path: string; write: boolean }[]; jdk?: string | null }[];
  credentials: { name: string; mode: "proxy" | "env"; upstream?: string | null; header?: string | null; format?: string | null; enabled: boolean; basic?: boolean }[];
  agentKeychain: boolean;
  gitSSH: boolean;
}

export interface CIRemoteInfo {
  provider: "GitLab" | "GitHub";
  origin: string;
  path: string;
  webUrl: string;
  pipelinesPage: string;
  readTokenPage: string;
  writeTokenPage: string;
  hasReadToken: boolean;
  hasWriteToken: boolean;
}
export interface Pipeline {
  id: number;
  iid: number;
  ref: string;
  sha: string;
  status: string;
  source: string;
  createdAt?: string | null;
  webUrl?: string | null;
  name?: string | null;
}
export interface Job {
  id: number;
  name: string;
  stage: string;
  status: string;
  duration?: number | null;
  allowFailure: boolean;
  webUrl?: string | null;
}
export interface CRSummary {
  number: number;
  title: string;
  author: string;
  source: string;
  target: string;
  state: "open" | "merged" | "closed";
  draft: boolean;
  updatedAt?: string | null;
  webUrl?: string | null;
}
export interface DiffRefs {
  base: string;
  start: string;
  head: string;
}
export interface CRDetail {
  summary: CRSummary;
  description: string;
  mergeability: string;
  pipelineStatus?: string | null;
  approvals: string[];
  changesRequested: string[];
  refs: DiffRefs;
}
export interface CRFile {
  path: string;
  oldPath?: string | null;
  status: string;
  diff: string;
  added: number;
  removed: number;
}
export interface CRComment {
  id: string;
  thread?: string | null;
  author: string;
  body: string;
  createdAt?: string | null;
  kind: string;
  anchor?: { path: string; newLine?: number | null; oldLine?: number | null } | null;
  resolved: boolean;
}

export interface ProjectInfo {
  root: string;
  name: string;
  isRepo: boolean;
}
export interface FsEntry {
  name: string;
  path: string;
  dir: boolean;
  excluded: boolean;
  symlink: boolean;
}
export interface FileContent {
  text?: string | null;
  binary: boolean;
  tooLarge: boolean;
  size: number;
  image?: string | null;
}

// ---------- Commands ----------


// ---------- Agent plugins (crates/hearth-plugins) ----------

export type PluginSource =
  | { kind: "relative"; path: string }
  | { kind: "git"; url: string; path?: string; ref?: string; sha?: string }
  | { kind: "unsupported"; description: string };
export interface PluginHook { event: string; matcher?: string | null; command: string }
export interface PluginServer { name: string; transport: string; target: string }
export interface PluginCapabilities {
  name?: string | null; version?: string | null; description?: string | null;
  commands: string[]; agents: string[]; skills: string[]; outputStyles: string[];
  hooks: PluginHook[]; mcpServers: PluginServer[]; lspServers: PluginServer[];
  domains: string[]; hash: string; executes: boolean;
}
export interface PluginMarketplace {
  name: string; source: string; description?: string | null; owner?: string | null;
  pluginCount: number; refreshed?: number | null; error?: string | null; local: boolean;
}
export interface PluginEntry {
  id: string; marketplace: string; name: string; displayName?: string | null; description: string;
  version?: string | null; author?: string | null; category?: string | null; tags: string[]; homepage?: string | null;
  source: PluginSource; supported: boolean; installed: boolean; installedVersion?: string | null; updateAvailable: boolean;
}
export interface InstalledPlugin {
  id: string; name: string; marketplace: string; description: string; version?: string | null; commit?: string | null;
  installedAt: number; agents: AgentKind[]; capabilities: PluginCapabilities; dir: string; updateAvailable: boolean; tampered: boolean;
}
// ---------- Language servers (crates/hearth-lsp) ----------

export type LspServerId = "java" | "typescript" | "go" | "rust" | "yaml" | "spring";
export interface LspServerStatus { id: LspServerId; name: string; languages: string; path?: string | null; managed: boolean; problem?: string | null; hint: string }
export interface LspEvent { root: string; server: LspServerId; state: "starting" | "ready" | "missing" | "error"; message?: string | null }
/** A raw LSP `CompletionItem`. */
export type LspItem = Record<string, unknown> & { label: string };
export interface LspCompletions { isIncomplete: boolean; items: LspItem[] }

export interface PluginCatalog { marketplaces: PluginMarketplace[]; plugins: PluginEntry[]; installed: InstalledPlugin[]; supportedAgents: AgentKind[] }
export interface PluginPreview {
  stagingId: string; id: string; name: string; marketplace: string; description: string; version?: string | null; commit?: string | null;
  files: number; bytes: number; capabilities: PluginCapabilities; readme?: string | null;
  previouslyApproved: boolean; installedVersion?: string | null; installedAgents: AgentKind[];
}

const d = (directory: string, rest: Record<string, unknown> = {}) => ({ directory, ...rest });

export const api = {
  appInfo: () => call<{ version: string; home: string; support: string; nono?: string | null; nonoVersion: string; agents: AgentInfo[] }>("app_info"),
  checkUpdate: () => call<UpdateInfo>("check_update"),
  sandboxSettings: () => call<SandboxSettings>("sandbox_settings"),
  installedJdks: () => call<Jdk[]>("installed_jdks"),
  defaultJdk: () => call<string | null>("default_jdk"),
  saveSandboxSettings: (settings: SandboxSettings) => call<void>("save_sandbox_settings", { settings }),
  exportSettings: (path: string, preferences: Record<string, unknown>) => call<void>("export_settings", { path, preferences }),
  previewSettingsImport: (path: string) => call<SettingsImport>("preview_settings_import", { path }),
  sandboxProfile: (purpose: { type: string; agent?: AgentKind }, directory?: string) => call<string>("sandbox_profile", { purpose, directory }),
  credentialSet: (name: string, secret: string) => call<void>("credential_set", { name, secret }),
  credentialDelete: (name: string) => call<void>("credential_delete", { name }),
  credentialExists: (name: string) => call<boolean>("credential_exists", { name }),

  agents: () => call<RunView[]>("agents_list"),
  agentKinds: () => call<AgentInfo[]>("agent_kinds"),
  agentStart: (kind: AgentKind, directory: string, options?: LaunchOptions, resumeSession?: string, login?: boolean, chat?: boolean) =>
    call<string>("agent_start", { kind, directory, options, resumeSession, login, chat }),
  agentChat: (id: string) => call<ChatView>("agent_chat", { id }),
  agentChatSend: (id: string, text: string, images?: ChatImage[]) => call<void>("agent_chat_send", { id, text, images }),
  agentChatCancel: (id: string) => call<void>("agent_chat_cancel", { id }),
  agentChatPermission: (id: string, item: string, option: string | null) => call<void>("agent_chat_permission", { id, item, option }),
  agentChatAnswer: (id: string, item: string, action: "accept" | "decline" | "cancel", content?: Record<string, unknown>) =>
    call<void>("agent_chat_answer", { id, item, action, content }),
  agentChatSetOption: (id: string, option: string, value: string) => call<ChatMeta>("agent_chat_set_option", { id, option, value }),
  agentSetChatMode: (id: string, chat: boolean) => call<void>("agent_set_chat_mode", { id, chat }),
  copilotConfigList: (directory: string, scope: CopilotScope) => call<Record<string, unknown>>("copilot_config_list", { directory, scope }),
  copilotConfigHelp: (directory: string) => call<CopilotSettingHelp[]>("copilot_config_help", { directory }),
  copilotConfigSet: (directory: string, scope: CopilotScope, key: string, value: string) => call<void>("copilot_config_set", { directory, scope, key, value }),
  copilotConfigRemove: (directory: string, scope: CopilotScope, key: string, item?: string) => call<void>("copilot_config_remove", { directory, scope, key, item }),
  agentResume: (id: string) => call<void>("agent_resume", { id }),
  agentStop: (id: string) => call<void>("agent_stop", { id }),
  agentRemove: (id: string) => call<void>("agent_remove", { id }),
  agentRename: (id: string, title: string) => call<void>("agent_rename", { id, title }),
  agentAcknowledge: (id: string) => call<void>("agent_acknowledge", { id }),
  agentWrite: (id: string, data: string, base64 = false) => call<void>("agent_write", { id, data, base64 }),
  agentResize: (id: string, cols: number, rows: number) => call<void>("agent_resize", { id, cols, rows }),
  agentSendPrompt: (id: string, text: string) => call<void>("agent_send_prompt", { id, text }),
  agentScrollback: (id: string) => call<string>("agent_scrollback", { id }),
  agentJournal: (id: string) => call<{ nodes: JournalNode[]; current?: string | null }>("agent_journal", { id }),
  agentRevoke: (id: string, node: string, reason: string) => call<void>("agent_revoke", { id, node, reason }),
  journalInstruction: () => call<string>("journal_instruction"),
  agentSetDark: (dark: boolean) => call<void>("agent_set_dark", { dark }),
  agentSetJournal: (on: boolean) => call<void>("agent_set_journal", { on }),
  terminalOpen: (directory: string, host: boolean) => call<string>("terminal_open", { directory, host }),
  terminalClose: (id: string) => call<void>("terminal_close", { id }),

  hooks: (directory: string) => call<HookSet>("hooks_load", d(directory)),
  hookTemplates: () => call<{ id: string; title: string; trigger: HookTrigger; matcher: string; isCommand: boolean; body: string }[]>("hook_templates"),
  hookCreate: (directory: string, hook: { name: string; description?: string; trigger: HookTrigger; matcher?: string; body: string; isCommand: boolean }) =>
    call<string>("hook_create", d(directory, { hook })),
  hookSetEnabled: (directory: string, file: string, index: number, enabled: boolean) => call<void>("hook_set_enabled", d(directory, { file, index, enabled })),
  hookDelete: (directory: string, file: string, index: number) => call<void>("hook_delete", d(directory, { file, index })),
  hookRun: (directory: string, hook: string, run?: string) => call<void>("hook_run", d(directory, { hook, run })),
  hookTrust: (directory: string, file: string) => call<void>("hook_trust", d(directory, { file })),
  hookActivity: () => call<HookActivity[]>("hook_activity"),

  projectOpen: (path: string) => call<ProjectInfo>("project_open", { path }),
  list: (directory: string, path: string) => call<FsEntry[]>("fs_list", d(directory, { path })),
  read: (directory: string, path: string) => call<FileContent>("fs_read", d(directory, { path })),
  write: (directory: string, path: string, text: string) => call<void>("fs_write", d(directory, { path, text })),
  create: (directory: string, path: string, dir: boolean) => call<void>("fs_create", d(directory, { path, dir })),
  rename: (directory: string, from: string, to: string) => call<void>("fs_rename", d(directory, { from, to })),
  trash: (directory: string, paths: string[]) => call<void>("fs_trash", d(directory, { paths })),
  reveal: (directory: string, path: string) => call<void>("fs_reveal", d(directory, { path })),

  gitSnapshot: (directory: string) => call<Snapshot>("git_snapshot", d(directory)),
  gitDiff: (directory: string, path: string, untracked: boolean, staged: boolean) => call<string>("git_diff", d(directory, { path, untracked, staged })),
  gitHead: (directory: string, path: string) => call<string | null>("git_head_content", d(directory, { path })),
  gitBranches: (directory: string) => call<Branch[]>("git_branches", d(directory)),
  gitCheckout: (directory: string, name: string) => call<string>("git_checkout", d(directory, { name })),
  gitCreateBranch: (directory: string, name: string) => call<string>("git_create_branch", d(directory, { name })),
  gitStage: (directory: string, paths: string[]) => call<string>("git_stage", d(directory, { paths })),
  gitUnstage: (directory: string, paths: string[]) => call<string>("git_unstage", d(directory, { paths })),
  gitStageAll: (directory: string) => call<string>("git_stage_all", d(directory)),
  gitUnstageAll: (directory: string) => call<string>("git_unstage_all", d(directory)),
  gitDiscard: (directory: string, paths: string[], untracked: string[]) => call<string>("git_discard", d(directory, { paths, untracked })),
  /** Appends patterns to the repository's top-level .gitignore; returns its path. */
  gitIgnore: (directory: string, patterns: string[]) => call<string>("git_ignore", d(directory, { patterns })),
  gitShow: (directory: string, commit: string) => call<string>("git_show", d(directory, { commit })),
  gitLog: (directory: string, ref?: string, limit?: number) => call<Commit[]>("git_log", d(directory, { ref, limit })),
  gitStashDiff: (directory: string, index: number) => call<string>("git_stash_diff", d(directory, { index })),
  gitBlame: (directory: string, path: string) => call<BlameLine[]>("git_blame", d(directory, { path })),
  checkpointList: (directory: string) => call<Checkpoint[]>("checkpoint_list", d(directory)),
  checkpointDiff: (directory: string, id: string) => call<string>("checkpoint_diff", d(directory, { id })),
  checkpointRestore: (directory: string, id: string) => call<Restored>("checkpoint_restore", d(directory, { id })),
  worktreeList: (directory: string) => call<Worktree[]>("worktree_list", d(directory)),
  worktreeCreate: (directory: string, branch: string) => call<string>("worktree_create", d(directory, { branch })),
  worktreeRemove: (path: string, force: boolean) => call<void>("worktree_remove", { path, force }),
  lspQuery: <T>(directory: string, path: string, version: number, text: string, query: LspQuery) => call<T | null>("lsp_query", d(directory, { path, version, text, query })),
  gitOp: (directory: string, op: GitOperation) => call<string>("git_op", d(directory, { op })),
  gitPull: (directory: string) => call<string>("git_pull", d(directory)),
  gitClone: (url: string, destination: string) => call<string>("git_clone", { url, destination }),
  gitGenerateMessage: (directory: string, kind: AgentKind) => call<string>("git_generate_message", d(directory, { kind })),

  ciRemote: (directory: string) => call<CIRemoteInfo | null>("ci_remote", d(directory)),
  ciTokenSave: (directory: string, writing: boolean, token: string) => call<void>("ci_token_save", d(directory, { writing, token })),
  ciTokenDelete: (directory: string, writing: boolean) => call<void>("ci_token_delete", d(directory, { writing })),
  ciIssues: (directory: string) => call<Issue[]>("ci_issues", d(directory)),
  ciCloseIssue: (directory: string, number: number, comment: string) => call<void>("ci_close_issue", d(directory, { number, comment })),
  ciPipelines: (directory: string, ref?: string) => call<Pipeline[]>("ci_pipelines", d(directory, { ref })),
  ciJobs: (directory: string, pipeline: number) => call<Job[]>("ci_jobs", d(directory, { pipeline })),
  ciLog: (directory: string, job: number) => call<string>("ci_log", d(directory, { job })),
  ciAction: (directory: string, action: Record<string, unknown>) => call<void>("ci_action", d(directory, { action })),
  crList: (directory: string, state: "open" | "merged" | "closed") => call<CRSummary[]>("cr_list", d(directory, { state })),
  crDetail: (directory: string, number: number) => call<CRDetail>("cr_detail", d(directory, { number })),
  crFiles: (directory: string, number: number) => call<CRFile[]>("cr_files", d(directory, { number })),
  crComments: (directory: string, number: number) => call<CRComment[]>("cr_comments", d(directory, { number })),
  crComment: (directory: string, number: number, body: string, refs: DiffRefs, anchor?: CRComment["anchor"]) => call<void>("cr_comment", d(directory, { number, body, refs, anchor })),
  crReply: (directory: string, number: number, thread: string, body: string) => call<void>("cr_reply", d(directory, { number, thread, body })),
  crMerge: (directory: string, number: number, options: { method: string; deleteSourceBranch: boolean; commitMessage?: string }, sha: string) => call<void>("cr_merge", d(directory, { number, options, sha })),
  crReview: (directory: string, number: number, verdict: "approve" | "requestChanges" | "comment", body: string) => call<void>("cr_review", d(directory, { number, verdict, body })),
  crCreate: (directory: string, request: { title: string; description: string; source: string; target: string; draft: boolean }) =>
    call<string>("cr_create", d(directory, { request })),

  buildScan: (directory: string) => call<BuildProject[]>("build_scan", d(directory)),
  buildRuns: () => call<BuildRunView[]>("build_runs"),
  buildStart: (directory: string, taskId: string, profile?: string, port?: number, debug?: boolean) => call<string>("build_start", d(directory, { taskId, profile, port, debug })),
  debugStart: (directory: string, target: { run?: string; port?: number }, breakpoints: { path: string; breakpoints: { line: number; condition?: string }[] }[]) =>
    call<string>("debug_start", d(directory, { ...target, breakpoints })),
  debugRequest: <T = any>(session: string, command: string, args: Record<string, unknown> = {}) => call<T>("debug_request", { session, command, arguments: args }),
  debugStop: (session: string) => call<void>("debug_stop", { session }),
  springIndex: (directory: string) => call<SpringProjectIndex[]>("spring_index", d(directory)),
  springActuator: <T = unknown>(directory: string, project: string, port: number, endpoint: ActuatorEndpoint) =>
    call<ActuatorReply<T>>("spring_actuator", d(directory, { project, port, endpoint })),
  buildStop: (id: string) => call<void>("build_stop", { id }),
  buildOutput: (id: string) => call<string>("build_output", { id }),
  buildClear: (directory: string) => call<void>("build_clear", d(directory)),
  dockerEngines: (fresh: boolean) => call<ContainerEngines>("docker_engines", { fresh }),
  dockerContainers: (engine: string) => call<ContainerInfo[]>("docker_containers", { engine }),
  dockerAction: (engine: string, id: string, action: ContainerAction) => call<void>("docker_action", { engine, id, action }),
  dockerLogs: (engine: string, id: string, tail: number) => call<string>("docker_logs", { engine, id, tail }),
  dockerImages: (engine: string) => call<string[]>("docker_images", { engine }),
  dockerCreate: (engine: string, spec: ContainerSpec) => call<string>("docker_create", { engine, spec }),
  dockerStartEngine: (engine: string) => call<void>("docker_start_engine", { engine }),
  dockerCreateLima: (name: string) => call<void>("docker_create_lima", { name }),
  mavenProjects: (directory: string) => call<MavenProject[]>("maven_projects", d(directory)),
  mavenRun: (directory: string, project: string, goals: string, opts: { profiles: string[]; offline: boolean; skipTests: boolean }) =>
    call<string>("maven_run", d(directory, { project, goals, ...opts })),

  searchEverywhere: (directory: string, query: string, scope: "all" | "files" | "symbols") => call<SearchItem[]>("search_everywhere", d(directory, { query, scope })),
  searchText: (directory: string, query: { text: string; caseSensitive: boolean; wholeWords: boolean; regex: boolean; mask?: string }) =>
    call<TextHit[]>("search_text", d(directory, { query })),
  findUsages: (directory: string, query: { text: string; allFiles: boolean; importsOnly: boolean; sourcePath?: string }, overrides?: Record<string, string>) =>
    call<UsageResult>("find_usages", d(directory, { query, overrides })),
  findDefinition: (directory: string, symbol: string, qualifier?: string, current?: string) => call<SymbolLocation[]>("find_definition", d(directory, { symbol, qualifier, current })),
  testReport: (directory: string) => call<TestReport>("test_report", d(directory)),

  plugins: (fetchMissing = true) => call<PluginCatalog>("plugin_catalog", { fetchMissing }),
  pluginMarketplaceAdd: (source: string) => call<PluginCatalog>("plugin_marketplace_add", { source }),
  pluginMarketplaceRefresh: (name?: string) => call<PluginCatalog>("plugin_marketplace_refresh", { name: name ?? null }),
  pluginMarketplaceRemove: (name: string) => call<PluginCatalog>("plugin_marketplace_remove", { name }),
  pluginPreview: (marketplace: string, name: string) => call<PluginPreview>("plugin_preview", { marketplace, name }),
  pluginPreviewDiscard: (stagingId: string) => call<void>("plugin_preview_discard", { stagingId }),
  pluginInstall: (stagingId: string, agents: AgentKind[]) => call<PluginCatalog>("plugin_install", { stagingId, agents }),
  pluginSetAgents: (id: string, agents: AgentKind[]) => call<PluginCatalog>("plugin_set_agents", { id, agents }),
  pluginUninstall: (id: string) => call<PluginCatalog>("plugin_uninstall", { id }),
  lspChange: (directory: string, path: string, version: number, text: string) => call<void>("lsp_change", d(directory, { path, version, text })),
  lspSaved: (directory: string, path: string) => call<void>("lsp_saved", d(directory, { path })),
  lspClose: (directory: string, path: string) => call<void>("lsp_close", d(directory, { path })),
  lspComplete: (directory: string, path: string, version: number, text: string, line: number, character: number, trigger?: string) =>
    call<LspCompletions>("lsp_complete", d(directory, { path, version, text, line, character, trigger: trigger ?? null })),
  lspResolve: (directory: string, path: string, item: LspItem) => call<LspItem>("lsp_resolve", d(directory, { path, item })),
  lspServers: () => call<LspServerStatus[]>("lsp_servers"),
  lspInstall: (id: LspServerId) => call<LspServerStatus>("lsp_install", { id }),
  lspUninstall: (id: LspServerId) => call<LspServerStatus>("lsp_uninstall", { id }),
  lspRestart: () => call<void>("lsp_restart"),
  mermaid: (directory: string) => call<MermaidDiagram[]>("mermaid_scan", d(directory)),

  specs: (directory: string) => call<SpecView[]>("specs_list", d(directory)),
  steering: (directory: string) => call<string[]>("steering_list", d(directory)),
  specCreate: (directory: string, name: string, idea: string, kind: string, guided: boolean, issue?: SpecIssue) => call<SpecView>("spec_create", d(directory, { name, idea, kind, guided, issue })),
  specStepApprove: (directory: string, id: string, step: KissStep) => call<SpecView>("spec_step_approve", d(directory, { id, step })),
  specStepRevoke: (directory: string, id: string, step: KissStep) => call<SpecView>("spec_step_revoke", d(directory, { id, step })),
  specNextIteration: (directory: string, id: string) => call<SpecView>("spec_next_iteration", d(directory, { id })),
  specApprove: (directory: string, id: string, phase: SpecPhase) => call<SpecView>("spec_approve", d(directory, { id, phase })),
  specRevoke: (directory: string, id: string, phase: SpecPhase) => call<SpecView>("spec_revoke", d(directory, { id, phase })),
  specSetTask: (directory: string, id: string, line: number, done: boolean) => call<SpecView>("spec_set_task", d(directory, { id, line, done })),
  specSetChecks: (directory: string, id: string, phase: SpecPhase, checks: number[]) => call<SpecView>("spec_set_checks", d(directory, { id, phase, checks })),
  specSetGuided: (directory: string, id: string, guided: boolean) => call<SpecView>("spec_set_guided", d(directory, { id, guided })),
  specPrompt: (directory: string, id: string | undefined, action: SpecAction, german: boolean) => call<string>("spec_prompt", d(directory, { id, action, german })),
};
