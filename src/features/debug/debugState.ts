// Java debugger: breakpoints (kept per project), the debug session and its DAP events.
// The backend attaches java-debug (inside jdtls) to the JVM's JDWP agent; this module drives
// the session with plain DAP requests.
import { useSyncExternalStore } from "react";
import { api, on, type BuildTask } from "../../lib/ipc";
import { attempt, fail, notify, openFile, showToolWindow } from "../../lib/actions";
import { get, set as setStore } from "../../lib/store";
import { lastProfile } from "../run/buildState";
import { t } from "../../lib/i18n";

export interface Breakpoint { line: number; condition?: string; /** false = kept but not sent to the program. */ enabled?: boolean }
export interface DapThread { id: number; name: string }
export interface DapFrame { id: number; name: string; line: number; column: number; source?: { name?: string; path?: string; sourceReference?: number } }
export interface DapVariable { name: string; value: string; type?: string; variablesReference: number; evaluateName?: string }
export interface DapScope { name: string; variablesReference: number; expensive?: boolean }

export interface DebugSession {
  id: string | null;
  title: string;
  /** Build run started for this session (stopped with it). */
  runId?: string;
  status: "attaching" | "running" | "suspended" | "ended";
  threads: DapThread[];
  threadId?: number;
  frames: DapFrame[];
  frameId?: number;
  reason?: string;
  console: { kind: "out" | "err" | "in" | "result" | "info"; text: string }[];
}

interface DebugState {
  root: string;
  /** Project-relative path → breakpoints. */
  breakpoints: Record<string, Breakpoint[]>;
  /** Project-relative path → verified flags from the last setBreakpoints (session only). */
  verified: Record<string, boolean[]>;
  session: DebugSession | null;
  /** Where the selected frame is suspended (project-relative path). */
  location: { path: string; line: number } | null;
  muted: boolean;
}

let state: DebugState = { root: "", breakpoints: {}, verified: {}, session: null, location: null, muted: false };
const subs = new Set<() => void>();
const update = (p: Partial<DebugState>) => { state = { ...state, ...p }; subs.forEach((f) => f()); };
const updateSession = (p: Partial<DebugSession>) => state.session && update({ session: { ...state.session, ...p } });

export const debugStore = {
  get: () => state,
  subscribe: (f: () => void) => { subs.add(f); return () => { subs.delete(f); }; },
};
export function useDebug<T>(sel: (s: DebugState) => T): T {
  return useSyncExternalStore(debugStore.subscribe, () => sel(state));
}

// ---------- Breakpoints ----------

const key = (root: string) => `hearth2:breakpoints:${root}`;

/** Loads the breakpoints of the open project (called when the root changes). */
export function loadBreakpoints(root: string) {
  if (root === state.root) return;
  let bps: Record<string, Breakpoint[]> = {};
  try { bps = JSON.parse(localStorage.getItem(key(root)) ?? "{}"); } catch { /* fresh */ }
  update({ root, breakpoints: bps, verified: {} });
}

const abs = (path: string) => `${state.root}/${path}`;
const rel = (path?: string) => (path && state.root && path.startsWith(state.root + "/") ? path.slice(state.root.length + 1) : null);

const syncTimers = new Map<string, number>();
function persist(path: string, list: Breakpoint[]) {
  const breakpoints = { ...state.breakpoints };
  if (list.length) breakpoints[path] = [...list].sort((a, b) => a.line - b.line);
  else delete breakpoints[path];
  update({ breakpoints });
  if (state.root) localStorage.setItem(key(state.root), JSON.stringify(breakpoints));
  // A running session gets the file's new breakpoints right away (debounced: line shifts while typing).
  const s = state.session;
  if (s?.id && s.status !== "ended") {
    clearTimeout(syncTimers.get(path));
    syncTimers.set(path, window.setTimeout(() => {
      api.debugRequest(s.id!, "setBreakpoints", { source: { path: abs(path) }, breakpoints: active(state.breakpoints[path] ?? []) }).catch(() => {});
    }, 400));
  }
}

export function toggleBreakpoint(path: string, line: number) {
  const list = state.breakpoints[path] ?? [];
  persist(path, list.some((b) => b.line === line) ? list.filter((b) => b.line !== line) : [...list, { line }]);
}

/** The editor moved breakpoints with the text (lines inserted or removed above them). */
export function setFileBreakpoints(path: string, lines: number[]) {
  const old = state.breakpoints[path] ?? [];
  if (old.length === lines.length && old.every((b, i) => b.line === lines[i])) return;
  persist(path, lines.map((line, i) => ({ ...old[i], line })));
}

export function setCondition(path: string, line: number, condition: string) {
  persist(path, (state.breakpoints[path] ?? []).map((b) => (b.line === line ? { ...b, condition: condition.trim() || undefined } : b)));
}

export function setEnabled(path: string, line: number, enabled: boolean) {
  persist(path, (state.breakpoints[path] ?? []).map((b) => (b.line === line ? { ...b, enabled: enabled ? undefined : false } : b)));
}

export function removeBreakpoint(path: string, line: number) {
  persist(path, (state.breakpoints[path] ?? []).filter((b) => b.line !== line));
}

export function setAllEnabled(enabled: boolean) {
  for (const [p, list] of Object.entries(state.breakpoints)) persist(p, list.map((b) => ({ ...b, enabled: enabled ? undefined : false })));
}

/** What the program gets: enabled breakpoints as DAP SourceBreakpoints (nothing while muted). */
const active = (list: Breakpoint[]) => (state.muted ? [] : list.filter((b) => b.enabled !== false).map(({ line, condition }) => (condition ? { line, condition } : { line })));

export function removeAllBreakpoints() {
  for (const p of Object.keys(state.breakpoints)) persist(p, []);
}

export function toggleMuted() {
  update({ muted: !state.muted });
  for (const p of Object.keys(state.breakpoints)) persist(p, state.breakpoints[p]);
}

const allBreakpoints = () =>
  Object.entries(state.breakpoints).map(([path, list]) => ({ path: abs(path), breakpoints: active(list) })).filter((f) => f.breakpoints.length);

// ---------- Session ----------

function begin(title: string, runId?: string) {
  update({ session: { id: null, title, runId, status: "attaching", threads: [], frames: [], console: [{ kind: "info", text: t("Waiting for the program's debug agent…") }] }, location: null, verified: {} });
  showToolWindow("debug");
}

async function connect(target: { run?: string; port?: number }) {
  try {
    const id = await api.debugStart(state.root, target, allBreakpoints());
    if (state.session?.status === "ended") { api.debugStop(id).catch(() => {}); return; }
    updateSession({ id, status: state.session?.status === "suspended" ? "suspended" : "running" });
    log("info", t("Debugger attached."));
  } catch (e) {
    updateSession({ status: "ended" });
    log("err", e instanceof Error ? e.message : String(e));
    fail(e, "Can't attach the debugger");
  }
}

/** Starts a debuggable build task (Spring Boot, tests) with the debugger attached. */
export async function debugTask(task: BuildTask, profile?: string) {
  const root = get().project?.root;
  if (!root) return;
  loadBreakpoints(root);
  if (state.session && state.session.status !== "ended") await stopDebugging();
  const runId = await attempt(() => api.buildStart(root, task.id, profile ?? lastProfile(task.id), undefined, true), t("Can't start the task"));
  if (!runId) return;
  setStore({ activeBuild: runId });
  begin(task.title, runId);
  await connect({ run: runId });
}

/** Attaches to a JVM started with `-agentlib:jdwp=…,server=y,address=<port>`. */
export async function attachToPort(port: number) {
  const root = get().project?.root;
  if (!root) return;
  loadBreakpoints(root);
  if (state.session && state.session.status !== "ended") await stopDebugging();
  begin(`localhost:${port}`);
  await connect({ port });
}

/** Detaches; a run started for debugging is stopped too (IDEA's Stop). */
export async function stopDebugging() {
  const s = state.session;
  if (!s) return;
  updateSession({ status: "ended" });
  update({ location: null });
  if (s.id) await api.debugStop(s.id).catch(() => {});
  if (s.runId) await api.buildStop(s.runId).catch(() => {});
}

export function clearSession() {
  update({ session: null, location: null, verified: {} });
}

function log(kind: DebugSession["console"][number]["kind"], text: string) {
  const s = state.session;
  if (s) updateSession({ console: [...s.console.slice(-1999), { kind, text }] });
}

const req = <T = any>(command: string, args: Record<string, unknown> = {}) => {
  const id = state.session?.id;
  return id ? api.debugRequest<T>(id, command, args) : Promise.reject(new Error(t("No debug session")));
};

/** Resume, step or pause the selected thread. */
export async function control(command: "continue" | "next" | "stepIn" | "stepOut" | "pause") {
  const s = state.session;
  if (!s?.id) return;
  const threadId = s.threadId ?? s.threads[0]?.id ?? (await refreshThreads())[0]?.id;
  if (threadId == null) return;
  if (command !== "pause") { updateSession({ status: "running", frames: [], frameId: undefined }); update({ location: null }); }
  await req(command, { threadId }).catch((e) => fail(e, "The debugger refused"));
}

async function refreshThreads(): Promise<DapThread[]> {
  const r = await req<{ threads: DapThread[] }>("threads").catch(() => ({ threads: [] as DapThread[] }));
  updateSession({ threads: r.threads });
  return r.threads;
}

export async function selectThread(threadId: number) {
  updateSession({ threadId });
  const r = await req<{ stackFrames: DapFrame[] }>("stackTrace", { threadId, startFrame: 0, levels: 200 }).catch(() => ({ stackFrames: [] as DapFrame[] }));
  updateSession({ frames: r.stackFrames });
  const top = r.stackFrames.find((f) => rel(f.source?.path)) ?? r.stackFrames[0];
  if (top) selectFrame(top);
}

export function selectFrame(f: DapFrame) {
  updateSession({ frameId: f.id });
  const path = rel(f.source?.path);
  update({ location: path ? { path, line: f.line } : null });
  if (path) openFile(path, f.line);
}

export const scopes = (frameId: number) => req<{ scopes: DapScope[] }>("scopes", { frameId }).then((r) => r.scopes);
export const variables = (ref: number) => req<{ variables: DapVariable[] }>("variables", { variablesReference: ref }).then((r) => r.variables);

export async function evaluate(expression: string) {
  const s = state.session;
  if (!s?.id || !expression.trim()) return;
  log("in", expression);
  try {
    const r = await req<{ result: string; type?: string }>("evaluate", { expression, frameId: s.frameId, context: "repl" });
    log("result", r.type ? `${r.result}  (${r.type})` : r.result);
  } catch (e) {
    log("err", e instanceof Error ? e.message : String(e));
  }
}

/** DAP events of the backend. Call once at startup. */
export function initDebugEvents() {
  return on<{ session: string; event: string; body: any }>("debug", async (e) => {
    let s = state.session;
    if (!s || (s.id && s.id !== e.session)) return;
    // Events can arrive while debug_start still runs (a test suspended at a breakpoint).
    if (!s.id && s.status !== "ended") { updateSession({ id: e.session }); s = state.session!; }
    switch (e.event) {
      case "stopped": {
        const reason = e.body?.reason ?? "pause";
        updateSession({ status: "suspended", reason, threadId: e.body?.threadId ?? s.threadId });
        await refreshThreads();
        const tid = e.body?.threadId ?? state.session?.threads[0]?.id;
        if (tid != null) await selectThread(tid);
        showToolWindow("debug");
        if (!document.hasFocus()) notify("info", t("Debugger paused"), `${s.title}: ${reason}`);
        break;
      }
      case "continued":
        if (e.body?.allThreadsContinued !== false || e.body?.threadId === s.threadId) {
          updateSession({ status: "running", frames: [], frameId: undefined });
          update({ location: null });
        }
        break;
      case "output":
        if (e.body?.category !== "telemetry" && e.body?.output) log(e.body.category === "stderr" ? "err" : "out", String(e.body.output).replace(/\n$/, ""));
        break;
      case "breakpoints": {
        const path = rel(e.body?.path);
        if (path && Array.isArray(e.body?.breakpoints)) update({ verified: { ...state.verified, [path]: e.body.breakpoints.map((b: { verified?: boolean }) => !!b.verified) } });
        break;
      }
      case "terminated":
      case "exited":
        if (s.status !== "ended") {
          updateSession({ status: "ended" });
          update({ location: null });
          log("info", t("Debugger detached."));
        }
        break;
    }
  });
}
