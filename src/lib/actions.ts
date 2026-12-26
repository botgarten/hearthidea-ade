// App-wide actions: projects, tabs, tool windows, notifications and backend events.
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import { api, on, HearthError, type AgentKind, type BuildEvent, type HostEvent, type LaunchOptions, type RunView } from "./ipc";
import { get, set, savedTabs, isShown, type Balloon, type EditorTab, type Layout, type Side, type Stage, type ToolWindowId } from "./store";
import { defaultSide, homeOf, isStaged, type WorkbenchView } from "./views";
import { t } from "./i18n";
import { chatEvent } from "../features/agents/chatStore";

// ---------- Notifications ----------

let balloonId = 0;
type Logged = Balloon & { time: number };
let logged: Logged[] = [];
const historySubs = new Set<() => void>();
/** All notifications of this session (Notifications tool window). */
export const history = {
  list: () => logged,
  subscribe: (f: () => void) => { historySubs.add(f); return () => { historySubs.delete(f); }; },
  clear: () => { logged = []; historySubs.forEach((f) => f()); },
};
export function notify(kind: Balloon["kind"], title: string, body?: string, action?: Balloon["action"]) {
  const id = ++balloonId;
  logged = [...logged.slice(-199), { id, kind, title, body, action, time: Date.now() }];
  historySubs.forEach((f) => f());
  if (!get().prefs.balloons && kind !== "error") return;
  set((s) => ({ balloons: [...s.balloons.slice(-3), { id, kind, title, body, action }] }));
  setTimeout(() => dismiss(id), kind === "error" ? 12000 : 6000);
}
export function dismiss(id: number) {
  set((s) => ({ balloons: s.balloons.filter((b) => b.id !== id) }));
}
export function fail(e: unknown, title = "Something went wrong") {
  const msg = e instanceof HearthError || e instanceof Error ? e.message : String(e);
  notify("error", t(title), msg);
}
/** Runs an async action and reports failures as a balloon. */
export async function attempt<T>(f: () => Promise<T>, title?: string): Promise<T | undefined> {
  try {
    return await f();
  } catch (e) {
    fail(e, title);
    return undefined;
  }
}

// ---------- Tool windows ----------

export function sideOf(id: ToolWindowId): Side {
  return get().layout.sides[id] ?? defaultSide(get().prefs.view, id);
}

// ---------- Views ----------

const home = () => homeOf(get().prefs.view);

/** Switches between the Agents view and the classic one; sessions, tabs and tool windows stay. */
export function setView(view: WorkbenchView) {
  const { prefs, tabs, activeTab } = get();
  if (prefs.view === view) return;
  set({ prefs: { ...prefs, view } });
  if (view === "classic") return;
  // Specs live on the stage there: an open spec tab moves over.
  const tab = tabs.find((x) => x.id === activeTab);
  if (tab?.kind === "spec") showStage({ view: "spec", spec: tab.specId });
  const rest = tabs.filter((x) => x.kind !== "spec");
  if (rest.length !== tabs.length) set({ tabs: rest, activeTab: tab?.kind === "spec" ? rest[0]?.id ?? null : activeTab });
}
export const toggleView = () => setView(get().prefs.view === "agents" ? "classic" : "agents");

/** Shows something in the centre of the Agents view. */
export function showStage(patch: Partial<Stage>) {
  set((s) => ({ stage: { ...s.stage, ...patch }, active: "stage", layout: s.layout.maximized && s.active !== "stage" ? { ...s.layout, maximized: false } : s.layout }));
}

function stageWindow(id: ToolWindowId) {
  if (id === "specs") showStage({ view: "spec" });
  else showStage({ view: id === "journal" ? "journal" : "session" });
}

/** Whether the user can see an agent session's conversation right now. */
function sessionVisible(id: string) {
  const { selectedRun, layout, prefs, stage } = get();
  if (selectedRun !== id) return false;
  return prefs.view === "agents" ? stage.view === "session" || (stage.view === "spec" && !!stage.spec && stage.dock) : isShown(layout, "chat");
}

/** Agents view: shows or hides the editor on the right; its tabs stay open. */
export function showEditor(on: boolean) {
  set((s) => ({ layout: { ...s.layout, editor: on, maximized: on ? s.layout.maximized : false }, active: on ? "editor" : home() }));
}

export const slotOf = (id: ToolWindowId): "open" | "split" => (get().layout.slots[id] === "split" ? "split" : "open");

/** Puts `id` into a slot of a side (and out of wherever it was shown before). */
function place(layout: Layout, id: ToolWindowId, side: Side, slot: "open" | "split"): Layout {
  const open = { ...layout.open };
  const split = { ...layout.split };
  for (const k of Object.keys(open) as Side[]) {
    if (open[k] === id) open[k] = null;
    if (split[k] === id) split[k] = null;
  }
  (slot === "split" ? split : open)[side] = id;
  const slots = { ...layout.slots };
  if (slot === "split") slots[id] = "split";
  else delete slots[id];
  return { ...layout, open, split, slots, sides: { ...layout.sides, [id]: side } };
}

export function toggleToolWindow(id: ToolWindowId) {
  if (isStaged(get().prefs.view, id)) return stageWindow(id);
  const side = sideOf(id);
  const slot = slotOf(id);
  const { layout, active } = get();
  const open = layout[slot][side] === id;
  // IDEA: clicking the active window's stripe button hides it; an open but inactive one gets focus.
  if (open && active === side) hideToolWindow(id);
  else set({ layout: { ...layout, [slot]: { ...layout[slot], [side]: id } }, active: side });
}

export function showToolWindow(id: ToolWindowId) {
  if (isStaged(get().prefs.view, id)) return stageWindow(id);
  const side = sideOf(id);
  const slot = slotOf(id);
  const { layout } = get();
  set({ layout: { ...layout, [slot]: { ...layout[slot], [side]: id } }, active: side });
}

/** Hides one tool window; the side stays open while its other slot shows something. */
export function hideToolWindow(id: ToolWindowId) {
  const side = sideOf(id);
  const { layout } = get();
  const open = { ...layout.open, [side]: layout.open[side] === id ? null : layout.open[side] };
  const split = { ...layout.split, [side]: layout.split[side] === id ? null : layout.split[side] };
  const empty = !open[side] && !split[side];
  set({ layout: { ...layout, open, split, maximized: empty ? false : layout.maximized }, ...(empty ? { active: home() } : {}) });
}

export function hideSide(side: Side) {
  const { layout } = get();
  set({ layout: { ...layout, open: { ...layout.open, [side]: null }, split: { ...layout.split, [side]: null }, maximized: false }, active: home() });
}

/** Maximizes the active area (tool window side or editor) or restores the layout. */
export function toggleMaximized() {
  set((s) => ({ layout: { ...s.layout, maximized: !s.layout.maximized } }));
}

export function moveToolWindow(id: ToolWindowId, side: Side) {
  set({ layout: place(get().layout, id, side, slotOf(id)), active: side });
}

/** Moves a tool window into the split slot of its side (next to the other one) or back. */
export function setSplit(id: ToolWindowId, split: boolean) {
  set({ layout: place(get().layout, id, sideOf(id), split ? "split" : "open"), active: sideOf(id) });
}

export function toggleStacked(side: Side) {
  const { layout } = get();
  set({ layout: { ...layout, stacked: { ...layout.stacked, [side]: !layout.stacked[side] } } });
}

// ---------- Projects ----------

export async function chooseProject() {
  const dir = await openDialog({ directory: true, multiple: false, title: t("Open Project…") });
  if (typeof dir === "string") await openProject(dir);
}

export async function openProject(path: string) {
  const info = await attempt(() => api.projectOpen(path), "Can't open the project");
  if (!info) return;
  const keep = get().runs.find((r) => r.id === get().selectedRun && r.directory === info.root);
  const saved = savedTabs(info.root);
  set((s) => ({
    project: info,
    recent: [info.root, ...s.recent.filter((r) => r !== info.root)].slice(0, 15),
    tabs: saved.tabs.filter((tb) => tb.kind === "file"),
    activeTab: saved.active,
    git: null,
    selectedRun: keep ? keep.id : s.runs.find((r) => r.directory === info.root && r.purpose === "session")?.id ?? null,
  }));
  if (get().stage.spec || get().stage.view === "new") set((s) => ({ stage: { ...s.stage, view: "session", spec: null } }));
  document.title = `${info.name} – HIDE`;
  refreshGit();
}

export function closeProject() {
  set({ project: null, tabs: [], activeTab: null, git: null });
  document.title = "HIDE";
}

// ---------- Editor tabs ----------

/** Line/column to reveal once the editor for a path is ready. */
export const reveal = new Map<string, { line: number; col?: number; length?: number }>();
const revealListeners = new Set<(path: string) => void>();
export function onReveal(f: (path: string) => void) {
  revealListeners.add(f);
  return () => { revealListeners.delete(f); };
}

export function openTab(tab: EditorTab) {
  if (get().prefs.view === "agents") {
    if (tab.kind === "spec") return showStage({ view: "spec", spec: tab.specId });
    if (!get().layout.editor) set((s) => ({ layout: { ...s.layout, editor: true } }));
  }
  set((s) => {
    const existing = s.tabs.find((x) => x.id === tab.id);
    // A pinned tab never falls back to preview when it is single-clicked again.
    if (existing && tab.kind === "file" && tab.preview && !(existing.kind === "file" && existing.preview)) tab = { ...tab, preview: false };
    let tabs = existing ? s.tabs.map((x) => (x.id === tab.id ? ({ ...x, ...tab } as EditorTab) : x)) : [...s.tabs];
    if (!existing) {
      // IDEA's preview tab: a single-clicked file reuses the one unpinned, unmodified preview tab.
      const reuse = tab.kind === "file" && tab.preview ? s.tabs.findIndex((x) => x.kind === "file" && x.preview && !s.dirty[x.id]) : -1;
      if (reuse >= 0) tabs[reuse] = tab;
      else {
        const i = s.tabs.findIndex((x) => x.id === s.activeTab);
        tabs.splice(i < 0 ? tabs.length : i + 1, 0, tab);
      }
    }
    if (tabs.length > 30) tabs = tabs.filter((x, i) => i >= tabs.length - 30 || x.id === tab.id || s.dirty[x.id]);
    // Previews keep the focus where it is (e.g. the Project tree), as in IDEA.
    return tab.kind === "file" && tab.preview ? { tabs, activeTab: tab.id } : { tabs, activeTab: tab.id, active: "editor" as const };
  });
}

export function openFile(path: string, line?: number, col?: number, length?: number) {
  if (line) {
    reveal.set(path, { line, col, length });
    revealListeners.forEach((f) => f(path));
  }
  openTab({ id: `file:${path}`, kind: "file", path, title: path.split("/").pop() ?? path, preview: false });
}

/** Opens a file in the preview tab (single click in the Project view); a double click or an edit pins it. */
export function previewFile(path: string) {
  openTab({ id: `file:${path}`, kind: "file", path, title: path.split("/").pop() ?? path, preview: true });
}

/** Turns a preview tab into a regular, pinned tab. */
export function pinTab(id: string) {
  if (!get().tabs.some((x) => x.id === id && x.kind === "file" && x.preview)) return;
  set((s) => ({ tabs: s.tabs.map((x) => (x.id === id && x.kind === "file" ? { ...x, preview: false } : x)) }));
}

/** Closes all editor tabs. */
export function closeAllTabs() {
  set({ tabs: [], activeTab: null });
  if (get().prefs.view === "agents") showEditor(false);
}

/** Shows an agent session (switching the workspace if needed). `beside` keeps an open spec on the stage. */
export async function openAgentTab(run: RunView, beside = false) {
  if (get().project?.root !== run.directory) await openProject(run.directory);
  set({ selectedRun: run.id });
  const { prefs, stage } = get();
  if (beside && prefs.view === "agents" && stage.view === "spec" && stage.spec) showStage({ dock: true });
  else showToolWindow("chat");
  if (run.status === "done" || run.status === "needsInput" || run.status === "blocked") api.agentAcknowledge(run.id).catch(() => {});
}

export function openDiff(path: string, staged: boolean, untracked: boolean) {
  openTab({ id: `diff:${staged ? "s" : "w"}:${path}`, kind: "diff", path, staged, untracked, title: path.split("/").pop() ?? path });
}

export function openMerge(path: string) {
  openTab({ id: `merge:${path}`, kind: "merge", path, title: path.split("/").pop() ?? path });
}

export function openCommitDiff(commit: string, title: string, text: string) {
  openTab({ id: `diff:c:${commit}`, kind: "diff", path: "", staged: false, untracked: false, commit, text, title });
}

export function closeTab(id: string) {
  set((s) => {
    const i = s.tabs.findIndex((x) => x.id === id);
    const tabs = s.tabs.filter((x) => x.id !== id);
    let activeTab = s.activeTab;
    if (s.activeTab === id) activeTab = tabs[Math.min(i, tabs.length - 1)]?.id ?? null;
    const dirty = { ...s.dirty };
    delete dirty[id];
    return { tabs, activeTab, dirty };
  });
  if (get().prefs.view === "agents" && !get().tabs.length) showEditor(false);
}

// ---------- Git ----------

let gitTimer: number | undefined;
export function refreshGit() {
  window.clearTimeout(gitTimer);
  gitTimer = window.setTimeout(async () => {
    const p = get().project;
    if (!p) return;
    try {
      const git = await api.gitSnapshot(p.root);
      if (get().project?.root === p.root) set({ git });
    } catch {
      /* not a repository */
    }
  }, 120);
}

// ---------- Agents ----------

/** Whether a new session of this agent starts as native chat (experimental). */
export function startsAsChat(kind: AgentKind) {
  const prefs = get().prefs;
  return (kind === "copilot" && prefs.copilotChat) || (kind === "claude" && prefs.claudeChat) || (kind === "codex" && prefs.codexChat);
}

export async function startAgent(kind: AgentKind, options?: LaunchOptions, directory?: string, resume?: string, login?: boolean, chat = startsAsChat(kind)) {
  const dir = directory ?? get().project?.root;
  if (!dir) {
    notify("warning", t("Open a project first."));
    return;
  }
  const id = await attempt(() => api.agentStart(kind, dir, options, resume, login, chat && !login), "Can't start the agent");
  if (!id) return;
  const runs = await api.agents();
  set({ runs });
  const run = runs.find((r) => r.id === id);
  if (run) openAgentTab(run, true);
  return id;
}

/** Starts a new session and gives it its first prompt. */
export async function startAgentWith(kind: AgentKind, text: string, directory?: string) {
  const id = await startAgent(kind, undefined, directory);
  if (!id) return false;
  // Give the CLI a moment to draw its prompt.
  await new Promise((r) => setTimeout(r, 2500));
  return (await attempt(() => api.agentSendPrompt(id, text).then(() => true), "Can't send the prompt")) ?? false;
}

/** Types a prompt into an agent session (the default one if none is given), starting one if needed. Resolves to whether it was sent. */
export async function sendToAgent(text: string, runId?: string): Promise<boolean> {
  const { runs, project, prefs, selectedRun } = get();
  let id = runId ?? selectedRun ?? undefined;
  let run = runs.find((r) => r.id === id && r.isRunning && r.directory === project?.root);
  if (!run) run = runs.find((r) => r.isRunning && r.directory === project?.root && r.purpose === "session" && r.kind !== "shell");
  if (!run) {
    id = await startAgent(prefs.defaultAgent as AgentKind);
    if (!id) return false;
    // Give the CLI a moment to draw its prompt.
    await new Promise((r) => setTimeout(r, 2500));
  } else {
    id = run.id;
    openAgentTab(run, true);
  }
  return (await attempt(() => api.agentSendPrompt(id!, text).then(() => true), "Can't send the prompt")) ?? false;
}

/** Sends `text` to a session of agent `kind` in this project, starting one if needed (e.g. a second agent as reviewer). */
export async function sendToAgentKind(kind: AgentKind, text: string) {
  const { runs, project } = get();
  const run = runs.find((r) => r.isRunning && r.kind === kind && r.directory === project?.root && r.purpose === "session");
  if (run) { await sendToAgent(text, run.id); return; }
  await startAgentWith(kind, text);
}

// ---------- Terminal output bus (xterm instances subscribe per id) ----------

const outputSubs = new Map<string, Set<(b64: string) => void>>();
export function onOutput(id: string, f: (b64: string) => void) {
  if (!outputSubs.has(id)) outputSubs.set(id, new Set());
  outputSubs.get(id)!.add(f);
  return () => { outputSubs.get(id)?.delete(f); };
}
const exitSubs = new Set<(id: string, code?: number | null) => void>();
export function onTerminalExit(f: (id: string, code?: number | null) => void) {
  exitSubs.add(f);
  return () => { exitSubs.delete(f); };
}
const buildOutputSubs = new Map<string, Set<(text: string) => void>>();
export function onBuildOutput(id: string, f: (text: string) => void) {
  if (!buildOutputSubs.has(id)) buildOutputSubs.set(id, new Set());
  buildOutputSubs.get(id)!.add(f);
  return () => { buildOutputSubs.get(id)?.delete(f); };
}
const journalSubs = new Set<(id: string) => void>();
export function onJournal(f: (id: string) => void) {
  journalSubs.add(f);
  return () => { journalSubs.delete(f); };
}
const fsSubs = new Set<(paths: string[]) => void>();
export function onFiles(f: (paths: string[]) => void) {
  fsSubs.add(f);
  return () => { fsSubs.delete(f); };
}

async function systemNotify(title: string, body: string) {
  try {
    let ok = await isPermissionGranted();
    if (!ok) ok = (await requestPermission()) === "granted";
    if (ok) sendNotification({ title, body });
  } catch {
    /* notifications unavailable */
  }
}

export function initEvents() {
  const offs = [
    on<HostEvent>("host", (e) => {
      switch (e.type) {
        case "runs":
          set((s) => ({ runs: e.runs, tabs: s.tabs.map((tb) => (tb.kind === "agent" ? { ...tb, title: e.runs.find((r) => r.id === tb.runId)?.title || tb.title } : tb)) }));
          break;
        case "output":
          outputSubs.get(e.id)?.forEach((f) => f(e.data));
          break;
        case "attention": {
          const { prefs } = get();
          const visible = sessionVisible(e.id);
          const label = e.status === "done" ? t("Done") : e.status === "blocked" ? t("Blocked") : t("Needs input");
          if (!visible || !document.hasFocus()) {
            notify(e.status === "done" ? "success" : "warning", `${e.title}: ${label}`, e.detail ?? undefined, {
              label: t("Open"),
              run: () => {
                const r = get().runs.find((x) => x.id === e.id);
                if (r) openAgentTab(r);
              },
            });
            if (prefs.notifyAttention && !document.hasFocus()) systemNotify(`${e.title}: ${label}`, e.detail ?? "");
          }
          break;
        }
        case "filesChanged":
          refreshGit();
          break;
        case "journal":
          journalSubs.forEach((f) => f(e.id));
          break;
        case "terminalExit":
          exitSubs.forEach((f) => f(e.id, e.code));
          break;
        case "hookActivity":
          break;
        case "chatItem":
        case "chatMeta":
        case "chatReset":
          chatEvent(e);
          break;
      }
    }),
    on<BuildEvent>("build", (e) => {
      if (e.type === "runs") {
        const prev = get().builds;
        set({ builds: e.runs });
        for (const r of e.runs) {
          const before = prev.find((p) => p.id === r.id);
          if (before?.state.state === "running" && r.state.state === "failed") {
            notify("error", `${r.task.title}: ${t("Failed")}`, r.note ?? (r.state.state === "failed" ? r.state.detail : undefined));
          }
        }
      } else buildOutputSubs.get(e.id)?.forEach((f) => f(e.text));
    }),
    on<{ root: string; paths: string[]; git: boolean }>("fs", (e) => {
      if (e.root !== get().project?.root) return;
      if (e.paths.length) set((s) => ({ fsTick: s.fsTick + 1 }));
      fsSubs.forEach((f) => f(e.paths));
      refreshGit();
    }),
  ];
  api.agents().then((runs) => set({ runs })).catch(() => {});
  api.buildRuns().then((builds) => set({ builds })).catch(() => {});
  return () => offs.forEach((o) => o());
}

export function isMac() {
  return navigator.platform.toLowerCase().includes("mac");
}
