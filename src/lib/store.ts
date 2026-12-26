// A small global store (useSyncExternalStore). State that outlives a window reload is
// persisted per key in localStorage.
import { useRef, useSyncExternalStore } from "react";
import type { ThemeId } from "./themes";
import { DEFAULT_LAYOUT, homeOf, type WorkbenchView } from "./views";
import type { BuildRunView, ProjectInfo, RunView, Snapshot, UsageResult, TextHit } from "./ipc";

export type ToolWindowId =
  | "project" | "agents" | "commit" | "specs" | "hooks"
  | "chat" | "journal" | "architecture" | "notifications" | "ci"
  | "run" | "services" | "git" | "terminal" | "find" | "tests" | "maven" | "debug" | "spring";
export type Side = "left" | "right" | "bottom";

export type EditorTab =
  | { id: string; kind: "file"; path: string; title: string; preview?: boolean }
  | { id: string; kind: "agent"; runId: string; title: string }
  | { id: string; kind: "diff"; path: string; title: string; staged: boolean; untracked: boolean; commit?: string; text?: string }
  | { id: string; kind: "merge"; path: string; title: string }
  | { id: string; kind: "spec"; specId: string; title: string }
  | { id: string; kind: "cr"; number: number; title: string };

export interface Balloon {
  id: number;
  kind: "info" | "success" | "warning" | "error";
  title: string;
  body?: string;
  action?: { label: string; run: () => void };
}

export interface FindResult {
  id: string;
  title: string;
  kind: "usages" | "text";
  usages?: UsageResult;
  hits?: TextHit[];
}

export interface Prefs {
  /** Workbench view: the agent in the centre, or the classic IDE layout. */
  view: WorkbenchView;
  theme: ThemeId;
  lang: "en" | "de";
  compact: boolean;
  /** Names below the icons of the tool window stripes. */
  stripeLabels: boolean;
  /** Tool windows listed under "More" in the stripe instead of having their own button. */
  stripeHidden: ToolWindowId[];
  autoSave: boolean;
  journal: boolean;
  defaultAgent: string;
  /** Experimental: GitHub Copilot CLI sessions start as native chat (ACP) instead of a terminal. */
  copilotChat: boolean;
  /** Experimental: new Claude Code sessions open as a native chat (SDK stream-json). */
  claudeChat: boolean;
  /** Experimental: new Codex sessions open as a native chat (app-server protocol). */
  codexChat: boolean;
  terminalOnHost: boolean;
  notifyAttention: boolean;
  checkUpdates: boolean;
  /** Appearance */
  uiFontSize: number;
  smoothScroll: boolean;
  /** Editor */
  editorFont: string;
  editorFontSize: number;
  editorLineHeight: number;
  ligatures: boolean;
  lineNumbers: boolean;
  wordWrap: boolean;
  highlightLine: boolean;
  showWhitespace: boolean;
  tabSize: number;
  /** Terminal */
  terminalFontSize: number;
  terminalCursorBlink: boolean;
  terminalScrollback: number;
  /** System */
  reopenProject: boolean;
  balloons: boolean;
}

export interface Layout {
  open: Record<Side, ToolWindowId | null>;
  size: Record<Side, number>;
  /** Which side a tool window sits on (users can move them). */
  sides: Partial<Record<ToolWindowId, Side>>;
  /** Second tool window of a side, shown next to the first (IDEA's split tool windows). */
  split: Record<Side, ToolWindowId | null>;
  /** Tool windows that live in the split slot of their side. */
  slots: Partial<Record<ToolWindowId, "split">>;
  /** Sides whose split is stacked (one above the other) instead of side by side. */
  stacked: Partial<Record<Side, boolean>>;
  maximized: boolean;
  /** Agents view: whether the editor shows (below the right tool window). */
  editor: boolean;
  /** Agents view: height of the right tool window above the editor. */
  companion: number;
}

/** What the centre of the Agents view shows. */
export interface Stage {
  view: "session" | "journal" | "spec" | "new";
  /** The open spec; null shows all specs. */
  spec: string | null;
  /** Whether the agent shows next to the spec. */
  dock: boolean;
}

/** Whether a tool window is shown in either slot of its side. */
export const isShown = (l: Layout, id: ToolWindowId) => Object.values(l.open).includes(id) || Object.values(l.split).includes(id);

export interface State {
  project: ProjectInfo | null;
  recent: string[];
  prefs: Prefs;
  /** Layout of the current view (each view keeps its own). */
  layout: Layout;
  active: Side | "editor" | "stage";
  stage: Stage;
  tabs: EditorTab[];
  activeTab: string | null;
  dirty: Record<string, boolean>;
  runs: RunView[];
  builds: BuildRunView[];
  activeBuild: string | null;
  git: Snapshot | null;
  balloons: Balloon[];
  find: FindResult[];
  activeFind: string | null;
  terminals: { id: string; title: string; host: boolean }[];
  activeTerminal: string | null;
  searchOpen: null | "all" | "files" | "symbols" | "actions" | "text";
  settingsOpen: null | string;
  dialog: null | { kind: string; data?: unknown };
  fsTick: number;
  selectedRun: string | null;
}

const load = <T,>(key: string, fallback: T): T => {
  try {
    const v = localStorage.getItem(`hearth2:${key}`);
    return v ? { ...fallback, ...JSON.parse(v) } : fallback;
  } catch {
    return fallback;
  }
};
const loadArr = <T,>(key: string): T[] => {
  try {
    return JSON.parse(localStorage.getItem(`hearth2:${key}`) ?? "[]");
  } catch {
    return [];
  }
};

const defaultPrefs: Prefs = {
  view: "agents",
  theme: "light",
  lang: navigator.language.startsWith("de") ? "de" : "en",
  compact: false,
  stripeLabels: false,
  stripeHidden: ["hooks", "architecture", "find"],
  autoSave: true,
  journal: true,
  defaultAgent: "claude",
  copilotChat: false,
  claudeChat: false,
  codexChat: false,
  terminalOnHost: false,
  notifyAttention: true,
  checkUpdates: true,
  uiFontSize: 13,
  smoothScroll: true,
  editorFont: "JetBrains Mono",
  editorFontSize: 13,
  editorLineHeight: 1.7,
  ligatures: true,
  lineNumbers: true,
  wordWrap: false,
  highlightLine: true,
  showWhitespace: false,
  tabSize: 4,
  terminalFontSize: 13,
  terminalCursorBlink: true,
  terminalScrollback: 10000,
  reopenProject: true,
  balloons: true,
};
export const DEFAULT_PREFS = defaultPrefs;

const LAYOUT_KEY: Record<WorkbenchView, string> = { classic: "layout2", agents: "layout-agents" };
const loadLayout = (view: WorkbenchView) => load(LAYOUT_KEY[view], DEFAULT_LAYOUT[view]);
const prefs = load("prefs", defaultPrefs);

let state: State = {
  project: null,
  recent: loadArr<string>("recent"),
  prefs,
  layout: loadLayout(prefs.view),
  active: homeOf(prefs.view),
  stage: { view: "session", spec: null, dock: true },
  tabs: [],
  activeTab: null,
  dirty: {},
  runs: [],
  builds: [],
  activeBuild: null,
  git: null,
  balloons: [],
  find: [],
  activeFind: null,
  terminals: [],
  activeTerminal: null,
  searchOpen: null,
  settingsOpen: null,
  dialog: null,
  fsTick: 0,
  selectedRun: null,
};

const listeners = new Set<() => void>();

export function get(): State {
  return state;
}

export function set(patch: Partial<State> | ((s: State) => Partial<State>)) {
  const p = typeof patch === "function" ? patch(state) : patch;
  // Switching the view swaps the layout with it.
  const swap = p.prefs && p.prefs.view !== state.prefs.view && !p.layout ? { layout: loadLayout(p.prefs.view), active: homeOf(p.prefs.view) } : null;
  state = { ...state, ...p, ...swap };
  if ("prefs" in p) localStorage.setItem("hearth2:prefs", JSON.stringify(state.prefs));
  if ("layout" in p) localStorage.setItem(`hearth2:${LAYOUT_KEY[state.prefs.view]}`, JSON.stringify(state.layout));
  if ("recent" in p) localStorage.setItem("hearth2:recent", JSON.stringify(state.recent));
  if (("tabs" in p || "activeTab" in p) && state.project) {
    const persist = state.tabs.filter((t) => t.kind === "file" || t.kind === "agent");
    localStorage.setItem(`hearth2:tabs:${state.project.root}`, JSON.stringify({ tabs: persist, active: state.activeTab }));
  }
  listeners.forEach((l) => l());
}

export function subscribe(l: () => void) {
  listeners.add(l);
  return () => listeners.delete(l);
}

function shallowEqual(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== "object" || typeof b !== "object" || !a || !b) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const ka = Object.keys(a), kb = Object.keys(b);
  if (ka.length !== kb.length) return false;
  return ka.every((k) => Object.is((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k]));
}

/**
 * Subscribes to a slice of the state. Selectors may derive new arrays/objects (e.g. `filter`):
 * the result is cached while the state is unchanged and kept while it is shallowly equal,
 * so `useSyncExternalStore` sees a stable snapshot.
 */
export function useStore<T>(selector: (s: State) => T): T {
  const cache = useRef<{ value: T } | null>(null);
  const getSnapshot = () => {
    const value = selector(state);
    const c = cache.current;
    if (c && shallowEqual(c.value, value)) return c.value;
    cache.current = { value };
    return value;
  };
  return useSyncExternalStore(subscribe, getSnapshot);
}

export function setPrefs(p: Partial<Prefs>) {
  set((s) => ({ prefs: { ...s.prefs, ...p } }));
}

export function savedTabs(root: string): { tabs: EditorTab[]; active: string | null } {
  try {
    return JSON.parse(localStorage.getItem(`hearth2:tabs:${root}`) ?? "") ?? { tabs: [], active: null };
  } catch {
    return { tabs: [], active: null };
  }
}
