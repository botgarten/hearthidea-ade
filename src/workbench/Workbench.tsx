import { kbd, isWindows } from "../lib/platform";
import { Suspense, useEffect, useRef, useState, type CSSProperties } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Icon, IconButton, Split, cx, useMenu, type MenuItem } from "../ui";
import { get, isShown, set, setPrefs, useStore, type Side, type ToolWindowId } from "../lib/store";
import { chooseProject, closeProject, closeTab, dismiss, hideSide, moveToolWindow, openProject, setSplit, showEditor, showToolWindow, sideOf, slotOf, toggleMaximized, toggleToolWindow, toggleView, refreshGit, isMac } from "../lib/actions";
import { editorShown, homeOf, isStaged, maximizedArea } from "../lib/views";
import { TOOL_WINDOWS, byId } from "./registry";
import { Stage } from "../features/stage/Stage";
import { AgentSidebar } from "../features/stage/AgentSidebar";
import { isSpringRun, useBuildProjects } from "../features/run/buildState";
import { useT } from "../lib/i18n";
import { gearMenu } from "../lib/mainMenu";
import { control, debugStore } from "../features/debug/debugState";
import { EditorArea } from "../features/editor/EditorArea";
import { RunWidget } from "../features/run/RunWidget";
import { BranchWidget } from "../features/vcs/BranchWidget";
import { SearchEverywhere } from "../features/search/SearchEverywhere";
import { SettingsDialog } from "../features/settings/SettingsDialog";
import { Dialogs } from "../features/dialogs/Dialogs";
import { Welcome } from "../features/welcome/Welcome";
import { SessionsWidget, SessionSwitcherHost } from "../features/agents/SessionSwitcher";

function ProjectWidget() {
  const t = useT();
  const project = useStore((s) => s.project);
  const recent = useStore((s) => s.recent);
  const menu = useMenu();
  const items = (): MenuItem[] => [
    { label: t("Open Project…"), icon: "folder", shortcut: "⌘O", run: chooseProject },
    { label: t("Clone Repository…"), icon: "vcs", run: () => set({ dialog: { kind: "clone" } }) },
    { separator: true },
    { header: t("Recent Projects") },
    ...recent.slice(0, 10).map((r) => ({ label: r.split("/").pop() + "  " + r.replace(/^\/Users\/[^/]+/, "~"), run: () => openProject(r) })),
    { separator: true },
    { label: t("Close Project"), run: closeProject, disabled: !project },
  ];
  return (
    <button className="widget bold" aria-haspopup="menu" onClick={(e) => menu(e, items())}>
      <span className="avatar">{(project?.name ?? "H").slice(0, 2).toUpperCase()}</span>
      <span className="w-text">{project?.name ?? "HIDE"}</span>
      <Icon name="chevron-down" className="chev" />
    </button>
  );
}

/** Switches the view. The icon is the window in small: the filled part is where the agent sits. */
function ViewSwitch() {
  const t = useT();
  const view = useStore((s) => s.prefs.view);
  const label = view === "agents" ? t("Switch to Classic View") : t("Switch to Agents View");
  return (
    <button className="tool view-switch" data-view={view} title={`${label} (${kbd("⌥⌘A")})`} aria-label={label} onClick={toggleView}>
      <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden>
        <rect x="1.5" y="2.5" width="13" height="11" rx="2.5" fill="none" stroke="currentColor" />
        <rect className="view-agent" x="5.25" y="4.5" width="5.5" height="7" rx="1" fill="currentColor" />
      </svg>
    </button>
  );
}

function TitleBar() {
  const t = useT();
  const menu = useMenu();
  const project = useStore((s) => s.project);
  const agentsView = useStore((s) => s.prefs.view === "agents");
  const sidebar = useStore((s) => !!s.layout.open.left);
  // Tauri's drag region: drag to move, double-click to zoom (like a native macOS title bar).
  // Only the bar itself and the spacer are regions; widgets and buttons keep their clicks.
  return (
    <div className="titlebar" data-tauri-drag-region>
      {project && agentsView && (
        <button className="tool" title={`${sidebar ? t("Hide Sessions") : t("Show Sessions")} (${kbd("⌘2")})`} aria-pressed={sidebar} onClick={() => (sidebar ? hideSide("left") : showToolWindow("agents"))}>
          <Icon name="list-files" />
        </button>
      )}
      <ProjectWidget />
      {project?.isRepo && <BranchWidget />}
      {!(project && agentsView && sidebar) && <SessionsWidget />}
      <div className="drag" data-tauri-drag-region />
      {project && <RunWidget />}
      <button className="tool" title={`${t("New Agent Session…")} (${kbd("⌃⇧A")})`} onClick={() => set({ dialog: { kind: "startAgent" } })} disabled={!project}>
        <Icon name="add" />
      </button>
      <button className="tool" title={`${t("Search Everywhere")} (${kbd("⇧⇧")})`} onClick={() => set({ searchOpen: "all" })} disabled={!project}>
        <Icon name="search" />
      </button>
      {project && <ViewSwitch />}
      <button className="tool" title={`${t("Settings…")} (${kbd("⌘,")})`} onClick={(e) => menu(e.currentTarget.getBoundingClientRect(), gearMenu())}>
        <Icon name="settings" />
      </button>
      {isWindows && <WindowControls />}
    </div>
  );
}

/** Windows: the frameless window's minimise / maximise / close, where macOS has its traffic lights. */
function WindowControls() {
  const t = useT();
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    const w = getCurrentWindow();
    let off: (() => void) | undefined;
    const sync = () => void w.isMaximized().then(setMaximized, () => {});
    sync();
    w.onResized(sync).then((u) => (off = u), () => {});
    return () => off?.();
  }, []);
  const w = () => getCurrentWindow();
  return (
    <div className="win-controls">
      <button className="win-btn" title={t("Minimize")} aria-label={t("Minimize")} onClick={() => void w().minimize()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden><path d="M0 5h10" stroke="currentColor" /></svg>
      </button>
      <button className="win-btn" title={maximized ? t("Restore Down") : t("Maximize")} aria-label={maximized ? t("Restore Down") : t("Maximize")} onClick={() => void w().toggleMaximize()}>
        {maximized ? (
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden fill="none" stroke="currentColor"><path d="M2.5 2.5V.5h7v7h-2" /><rect x=".5" y="2.5" width="7" height="7" /></svg>
        ) : (
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden fill="none" stroke="currentColor"><rect x=".5" y=".5" width="9" height="9" /></svg>
        )}
      </button>
      <button className="win-btn close" title={t("Close")} aria-label={t("Close")} onClick={() => void w().close()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden stroke="currentColor"><path d="M0 0l10 10M10 0L0 10" /></svg>
      </button>
    </div>
  );
}

function Stripe({ side }: { side: "left" | "right" }) {
  const t = useT();
  const layout = useStore((s) => s.layout);
  const active = useStore((s) => s.active);
  const view = useStore((s) => s.prefs.view);
  const labels = useStore((s) => s.prefs.stripeLabels);
  const hidden = useStore((s) => s.prefs.stripeHidden);
  const editor = useStore((s) => s.layout.editor);
  const tabCount = useStore((s) => s.tabs.length);
  const isRepo = useStore((s) => !!s.project?.isRepo);
  const attention = useStore((s) => s.runs.filter((r) => r.directory === s.project?.root && (r.status === "needsInput" || r.status === "blocked")).length);
  const running = useStore((s) => s.builds.filter((b) => b.root === s.project?.root && b.state.state === "running").length);
  const changes = useStore((s) => s.git?.changes.length ?? 0);
  const buildProjects = useBuildProjects().projects;
  const hasMaven = buildProjects.some((p) => p.tools.includes("Maven"));
  const hasSpring = buildProjects.some((p) => p.tasks.some(isSpringRun));
  const menu = useMenu();
  const stripeMenu = (e: React.MouseEvent, id: ToolWindowId) => {
    e.preventDefault();
    const split = slotOf(id) === "split";
    menu(e, [
      { label: split ? t("Show in Main Area") : t("Show Split (Next to the Other)"), icon: "split-v", run: () => setSplit(id, !split) },
      { separator: true },
      { header: t("Move to") },
      ...(view === "agents" ? [] : [{ label: t("Left"), icon: "chevron-left" as const, run: () => moveToolWindow(id, "left"), disabled: sideOf(id) === "left" }]),
      { label: t("Right"), icon: "chevron-right", run: () => moveToolWindow(id, "right"), disabled: sideOf(id) === "right" },
      { label: t("Bottom"), icon: "chevron-down", run: () => moveToolWindow(id, "bottom"), disabled: sideOf(id) === "bottom" },
      { separator: true },
      hidden.includes(id)
        ? { label: t("Always Show in the Stripe"), run: () => setPrefs({ stripeHidden: hidden.filter((x) => x !== id) }) }
        : { label: t("Move to “More”"), run: () => setPrefs({ stripeHidden: [...hidden, id] }) },
      { label: labels ? t("Hide Names") : t("Show Names"), run: () => setPrefs({ stripeLabels: !labels }) },
    ]);
  };
  const available = TOOL_WINDOWS.filter((w) => !isStaged(view, w.id) && (!w.needsRepo || isRepo) && (!w.needsMaven || hasMaven) && (!w.needsSpring || hasSpring));
  // Rarely used tool windows sit under "More" until they are open.
  const tucked = (id: ToolWindowId) => hidden.includes(id) && !isShown(layout, id);
  const more = available.filter((w) => tucked(w.id));
  const moreMenu = (e: React.MouseEvent) => menu(e, [
    { header: t("More Tool Windows") },
    ...more.map((w) => ({ label: t(w.title), icon: w.icon, shortcut: w.shortcut, run: () => showToolWindow(w.id) })),
    { separator: true },
    { label: labels ? t("Hide Names") : t("Show Names"), run: () => setPrefs({ stripeLabels: !labels }) },
    { label: t("Show All in the Stripe"), run: () => setPrefs({ stripeHidden: [] }) },
  ]);
  // IDEA: each side lists its main tool windows, then (after a divider) those of the split slot.
  const buttons = (onSide: Side) => {
    const list = available.filter((w) => sideOf(w.id) === onSide && !tucked(w.id));
    const main = list.filter((w) => slotOf(w.id) === "open");
    const split = list.filter((w) => slotOf(w.id) === "split");
    return [...main.map(button(onSide)), ...(split.length ? [<span key={`sep-${onSide}`} className="stripe-sep" />] : []), ...split.map(button(onSide))];
  };
  const button = (onSide: Side) => (w: (typeof TOOL_WINDOWS)[number]) => {
      const open = layout[slotOf(w.id)][onSide] === w.id;
      const badge =
        w.id === "agents" && attention ? <span className="badge warn">{attention}</span>
        : (w.id === "run" || w.id === "services") && running ? <span className="badge">{running}</span>
        : w.id === "commit" && changes ? <span className="badge dot-only" /> : null;
      return (
        <button
          key={w.id}
          className={cx("stripe-btn", open && (active === onSide ? "active" : "open"))}
          title={`${t(w.title)}${w.shortcut ? ` (${kbd(w.shortcut)})` : ""}`}
          aria-pressed={open}
          onClick={() => toggleToolWindow(w.id)}
          onContextMenu={(e) => stripeMenu(e, w.id)}
        >
          <Icon name={w.icon} size={20} />
          {labels && <span className="stripe-label">{t(w.title)}</span>}
          {badge}
        </button>
      );
  };
  return (
    <nav className={cx("stripe", side, labels && "labels")} aria-label={`${side} tool windows`}>
      {view === "agents" && (
        <button className={cx("stripe-btn", editor && (active === "editor" ? "active" : "open"))} title={editor ? t("Hide Editor (Tabs Stay Open)") : t("Show Editor")} aria-pressed={editor} onClick={() => showEditor(!editor)}>
          <Icon name="edit-source" size={20} />
          {labels && <span className="stripe-label">{t("Editor")}</span>}
          {tabCount > 0 && <span className="badge">{tabCount}</span>}
        </button>
      )}
      {view === "agents" && <span className="stripe-sep" />}
      {buttons(side)}
      {more.length > 0 && (side === "left" || view === "agents") && (
        <button className="stripe-btn" title={t("More Tool Windows")} aria-haspopup="menu" onClick={moreMenu}>
          <Icon name="more-horizontal" size={20} />
          {labels && <span className="stripe-label">{t("More")}</span>}
        </button>
      )}
      <span className="spacer" />
      {(side === "left" || view === "agents") && buttons("bottom")}
    </nav>
  );
}

function View({ id }: { id: ToolWindowId }) {
  const W = byId[id].view;
  return (
    <Suspense fallback={<div className="empty" />}>
      <W />
    </Suspense>
  );
}

function Area({ side }: { side: Side }) {
  const id = useStore((s) => s.layout.open[side]);
  const second = useStore((s) => s.layout.split[side]);
  const stacked = useStore((s) => !!s.layout.stacked[side]);
  const size = useStore((s) => s.layout.size[side]);
  const maximized = useStore((s) => maximizedArea(s) === side);
  if (!id && !second) return null;
  return (
    <div
      className={`island area-${side}`}
      data-max={maximized || undefined}
      onMouseDown={() => get().active !== side && set({ active: side })}
      onFocus={() => get().active !== side && set({ active: side })}
    >
      {id && second ? (
        // Keyed by direction: the splitter remembers one size per side and direction.
        <Split key={stacked ? "v" : "h"} dir={stacked ? "v" : "h"} initial={(side === "bottom") === stacked ? Math.round(size / 2) : side === "bottom" ? 500 : 300} min={120} storageKey={`tw-${side}-${stacked ? "v" : "h"}`}>
          <View id={id} />
          <View id={second} />
        </Split>
      ) : (
        <View id={(id ?? second)!} />
      )}
    </div>
  );
}

function GapHandle({ side }: { side: Side | "companion" }) {
  const start = (e: React.MouseEvent) => {
    e.preventDefault();
    const grid = (e.currentTarget.parentElement as HTMLElement).getBoundingClientRect();
    const move = (ev: MouseEvent) => {
      const { layout } = get();
      if (side === "companion") {
        const bottom = layout.open.bottom || layout.split.bottom ? layout.size.bottom : 0;
        set({ layout: { ...layout, companion: Math.round(Math.max(100, Math.min(grid.height - bottom - 140, ev.clientY - grid.top))) } });
        return;
      }
      let v = side === "left" ? ev.clientX - grid.left : side === "right" ? grid.right - ev.clientX : grid.bottom - ev.clientY;
      const max = side === "bottom" ? grid.height - 80 : grid.width - 260;
      v = Math.max(120, Math.min(max, v));
      set({ layout: { ...layout, size: { ...layout.size, [side]: Math.round(v) } } });
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      document.body.style.cursor = "";
    };
    document.body.style.cursor = side === "bottom" || side === "companion" ? "row-resize" : "col-resize";
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };
  return <div className={`gap-handle g-${side}`} onMouseDown={start} role="separator" aria-orientation={side === "bottom" || side === "companion" ? "horizontal" : "vertical"} />;
}

function StatusBar() {
  const t = useT();
  const project = useStore((s) => s.project);
  const tab = useStore((s) => s.tabs.find((x) => x.id === s.activeTab));
  const runs = useStore((s) => s.runs.filter((r) => r.directory === s.project?.root && r.isRunning));
  const builds = useStore((s) => s.builds.filter((b) => b.state.state === "running"));
  const crumbs = tab && (tab.kind === "file" || tab.kind === "diff") && tab.path ? tab.path.split("/") : [];
  return (
    <footer className="statusbar">
      <div className="sb-item crumbs">
        {project && <span>{project.name}</span>}
        {crumbs.map((c, i) => (
          <span key={i} className="row">
            <Icon name="chevron-right" size={12} />
            <span>{c}</span>
          </span>
        ))}
      </div>
      <span className="spacer" />
      {/* Branch and a single running task already show in the title bar. */}
      {builds.length > 1 && (
        <button className="sb-btn" onClick={() => showToolWindow("run")}>
          <Icon name="run-play" size={14} /> {builds.map((b) => b.task.title).join(", ")}
        </button>
      )}
      {runs.length > 0 && (
        <button className="sb-btn" onClick={() => showToolWindow("chat")} title={t("Agent Chat")}>
          <Icon name="agents" size={14} /> {runs.length} {t("running")}
        </button>
      )}
      <button className="sb-btn" onClick={() => set({ settingsOpen: "sandbox" })} title={t("Sandbox")}>
        <Icon name="locked" size={14} /> nono
      </button>
    </footer>
  );
}

function Balloons() {
  const balloons = useStore((s) => s.balloons);
  return (
    <div className="balloons" aria-live="polite">
      {balloons.map((b) => (
        <div key={b.id} className="balloon" role="status">
          <Icon name={b.kind === "error" ? "error" : b.kind === "warning" ? "warning" : b.kind === "success" ? "success" : "info"} />
          <div className="grow">
            <div className="b-title">{b.title}</div>
            {b.body && <div className="b-body">{b.body}</div>}
            {b.action && (
              <button className="link small" style={{ marginTop: 6 }} onClick={() => { b.action!.run(); dismiss(b.id); }}>
                {b.action.label}
              </button>
            )}
          </div>
          <IconButton icon="close" title="Close" size="small" onClick={() => dismiss(b.id)} />
        </div>
      ))}
    </div>
  );
}

const SHORTCUTS: Record<string, ToolWindowId> = { "1": "project", "2": "agents", "0": "commit", "4": "run", "5": "debug", "8": "services", "9": "git", "3": "find" };

function useKeymap() {
  const lastShift = useRef(0);
  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      const mod = isMac() ? e.metaKey : e.ctrlKey;
      const { project, activeTab, active, prefs } = get();
      if (e.key === "Shift" && !e.repeat && !mod && !e.altKey) {
        const now = Date.now();
        if (now - lastShift.current < 350 && project) {
          set({ searchOpen: "all" });
          lastShift.current = 0;
        } else lastShift.current = now;
        return;
      }
      if (mod && e.key === ",") { e.preventDefault(); set({ settingsOpen: "appearance" }); return; }
      if (!project) {
        if (mod && e.key.toLowerCase() === "o") { e.preventDefault(); chooseProject(); }
        return;
      }
      // Debugger (IDEA keys): F9 resume, F8 step over, F7 step into, ⇧F8 step out.
      const dbg = debugStore.get().session;
      if (dbg?.status === "suspended" && !mod && !e.altKey && ["F7", "F8", "F9"].includes(e.key)) {
        e.preventDefault();
        control(e.key === "F9" ? "continue" : e.key === "F7" ? "stepIn" : e.shiftKey ? "stepOut" : "next");
        return;
      }
      if (mod && e.altKey && !e.shiftKey && e.code === "KeyA") { e.preventDefault(); if (!e.repeat) toggleView(); return; }
      if (mod && !e.shiftKey && !e.altKey && SHORTCUTS[e.key]) { e.preventDefault(); toggleToolWindow(SHORTCUTS[e.key]); return; }
      if (mod && e.key.toLowerCase() === "k" && !e.shiftKey) { e.preventDefault(); showToolWindow("commit"); return; }
      if (mod && e.key.toLowerCase() === "t" && !e.shiftKey) { e.preventDefault(); set({ dialog: { kind: "update" } }); return; }
      if (mod && e.shiftKey && e.key.toLowerCase() === "f") { e.preventDefault(); set({ dialog: { kind: "findInFiles" } }); return; }
      if (mod && e.shiftKey && e.key.toLowerCase() === "o") { e.preventDefault(); set({ searchOpen: "files" }); return; }
      if (mod && e.altKey && e.code === "KeyO") { e.preventDefault(); set({ searchOpen: "symbols" }); return; }
      if (mod && e.shiftKey && e.key.toLowerCase() === "a") { e.preventDefault(); set({ searchOpen: "actions" }); return; }
      if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "a") { e.preventDefault(); set({ dialog: { kind: "startAgent" } }); return; }
      if (mod && e.shiftKey && e.key.toLowerCase() === "c") { e.preventDefault(); toggleToolWindow("chat"); return; }
      if (e.altKey && e.key === "F12") { e.preventDefault(); toggleToolWindow("terminal"); return; }
      // ⇧⌘. (German: ⇧⌘:): matched by the physical key, since with ⌘ held the reported
      // character depends on layout and WebView ("." / ":" / ">").
      if (mod && e.shiftKey && !e.altKey && (e.code === "Period" || [".", ":", ">"].includes(e.key))) { e.preventDefault(); if (!e.repeat) toggleMaximized(); return; }
      if (e.shiftKey && e.key === "Escape" && active !== "stage" && (active !== "editor" || prefs.view === "agents")) { e.preventDefault(); if (active === "editor") showEditor(false); else hideSide(active); return; }
      if (e.key === "Escape" && active !== homeOf(prefs.view) && !document.querySelector(".popup, .dialog, .se")) {
        set({ active: homeOf(prefs.view) });
        return;
      }
      if (mod && e.key.toLowerCase() === "w" && activeTab && active === "editor") { e.preventDefault(); closeTab(activeTab); return; }
      if (mod && e.key === "r" && !e.shiftKey && !e.altKey) e.preventDefault(); // no WebView reload
    };
    window.addEventListener("keydown", down);
    return () => window.removeEventListener("keydown", down);
  }, []);
}

export function Workbench() {
  const project = useStore((s) => s.project);
  const layout = useStore((s) => s.layout);
  const maximized = useStore(maximizedArea);
  const agentsView = useStore((s) => s.prefs.view === "agents");
  const editor = useStore(editorShown);
  const searchOpen = useStore((s) => s.searchOpen);
  const settingsOpen = useStore((s) => s.settingsOpen);
  useKeymap();
  useEffect(() => {
    const focus = () => refreshGit();
    window.addEventListener("focus", focus);
    return () => window.removeEventListener("focus", focus);
  }, []);

  const shown = (side: Side) => !!(layout.open[side] || layout.split[side]);
  const companion = agentsView && shown("right") && editor;
  const px = (side: Side) => (shown(side) ? `${layout.size[side]}px` : "0px");
  const gap = (side: Side) => (shown(side) ? "var(--island-gap)" : "0px");
  const style = {
    "--tw-left": px("left"),
    "--tw-right": agentsView && editor ? `${layout.size.right}px` : px("right"),
    "--tw-bottom": px("bottom"),
    "--gap-left": gap("left"),
    "--gap-right": agentsView && editor ? "var(--island-gap)" : gap("right"),
    "--gap-bottom": gap("bottom"),
    // Right column of the Agents view: tool window above, editor below.
    "--side-top": !editor ? "minmax(0, 1fr)" : companion ? `minmax(0, ${layout.companion}px)` : "0px",
    "--side-gap": companion ? "var(--island-gap)" : "0px",
    "--side-editor": !editor ? "0px" : "minmax(120px, 1fr)",
  } as CSSProperties;

  return (
    <div className="workbench">
      <TitleBar />
      {project ? (
        <div className="frame">
          {!agentsView && <Stripe side="left" />}
          <div className={cx("grid", agentsView && "agents")} style={style} data-maximized={layout.maximized || undefined}>
            {agentsView ? layout.open.left && (
              <div className="island area-left" data-max={maximized === "left" || undefined} onMouseDown={() => get().active !== "left" && set({ active: "left" })}>
                <AgentSidebar />
              </div>
            ) : <Area side="left" />}
            {shown("left") && <GapHandle side="left" />}
            {agentsView && (
              <div className="island area-stage" data-max={maximized === "stage" || undefined} data-focus-scope onMouseDown={() => get().active !== "stage" && set({ active: "stage" })}>
                <Stage />
              </div>
            )}
            {/* Always mounted, at the same place in both views: open editors keep their state. */}
            <div className="island area-editor" hidden={!editor} data-max={maximized === "editor" || undefined} data-focus-scope onMouseDown={() => get().active !== "editor" && set({ active: "editor" })}>
              <EditorArea />
            </div>
            {(shown("right") || (agentsView && editor)) && <GapHandle side="right" />}
            {companion && <GapHandle side="companion" />}
            <Area side="right" />
            {shown("bottom") && <GapHandle side="bottom" />}
            <Area side="bottom" />
          </div>
          <Stripe side="right" />
        </div>
      ) : (
        <Welcome />
      )}
      <StatusBar />
      <Balloons />
      {searchOpen && project && <SearchEverywhere initial={searchOpen} />}
      {settingsOpen && <SettingsDialog initial={settingsOpen} />}
      <Dialogs />
      <SessionSwitcherHost />
    </div>
  );
}
