// The two workbench views. Both show the same tool windows, tabs and sessions; each keeps its
// own layout. "agents": the agent is the centre (the stage), files and editor sit on the right.
// "classic": the IntelliJ layout with the editor in the centre.
import type { Layout, Side, State, ToolWindowId } from "./store";

export type WorkbenchView = "agents" | "classic";

const CLASSIC_SIDE: Record<ToolWindowId, Side> = {
  agents: "left", project: "left", commit: "left", specs: "left", hooks: "left",
  chat: "right", journal: "right", architecture: "right", notifications: "right", maven: "right", spring: "right",
  run: "bottom", debug: "bottom", services: "bottom", git: "bottom", ci: "bottom", terminal: "bottom", find: "bottom", tests: "bottom",
};

/** Tool windows that are part of the stage in the Agents view instead of sitting on a side. */
const STAGED: ToolWindowId[] = ["chat", "specs", "journal"];
export const isStaged = (view: WorkbenchView, id: ToolWindowId) => view === "agents" && STAGED.includes(id);

/** In the Agents view the left side belongs to the session list; everything else moves right. */
export function defaultSide(view: WorkbenchView, id: ToolWindowId): Side {
  const side = CLASSIC_SIDE[id];
  return view === "agents" && side === "left" && id !== "agents" ? "right" : side;
}

const base = {
  sides: {},
  split: { left: null, right: null, bottom: null },
  slots: {},
  stacked: {},
  maximized: false,
  editor: false,
  companion: 280,
};
export const DEFAULT_LAYOUT: Record<WorkbenchView, Layout> = {
  classic: { ...base, open: { left: "agents", right: "chat", bottom: null }, size: { left: 300, right: 560, bottom: 300 } },
  agents: { ...base, open: { left: "agents", right: "project", bottom: null }, size: { left: 280, right: 440, bottom: 280 } },
};

/** The central area: gets the focus when nothing else has it. */
export const homeOf = (view: WorkbenchView): "stage" | "editor" => (view === "agents" ? "stage" : "editor");

/** Whether the editor area shows: always in the classic view, on demand in the Agents view. */
export const editorShown = (s: { layout: Pick<Layout, "editor">; prefs: { view: WorkbenchView } }) => s.prefs.view === "classic" || s.layout.editor;

/** What fills the window while maximized: the active area, or the centre if that one shows nothing. */
export function maximizedArea(s: { layout: Layout; active: State["active"]; prefs: { view: WorkbenchView } }): State["active"] | null {
  const { layout, active } = s;
  if (!layout.maximized) return null;
  const home = homeOf(s.prefs.view);
  if (active === "stage" || active === home) return home;
  if (active === "editor") return editorShown(s) ? "editor" : home;
  return layout.open[active] || layout.split[active] ? active : home;
}
