import { Suspense, useEffect, useRef, type CSSProperties } from "react";
import { Icon, IconButton, cx, useMenu, type MenuItem } from "../ui";
import { get, set, useStore, type Side, type ToolWindowId } from "../lib/store";
import { chooseProject, closeProject, closeTab, dismiss, hideSide, openProject, showToolWindow, sideOf, toggleToolWindow, refreshGit, isMac } from "../lib/actions";
import { TOOL_WINDOWS, byId } from "./registry";
import { useBuildProjects } from "../features/run/buildState";
import { useT } from "../lib/i18n";
import { gearMenu } from "../lib/mainMenu";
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
      <span className="w-text">{project?.name ?? "HearthIDEA ADE"}</span>
      <Icon name="chevron-down" className="chev" />
    </button>
  );
}

function TitleBar() {
  const t = useT();
  const menu = useMenu();
  const project = useStore((s) => s.project);
  // Tauri's drag region: drag to move, double-click to zoom (like a native macOS title bar).
  // Only the bar itself and the spacer are regions; widgets and buttons keep their clicks.
  return (
    <div className="titlebar" data-tauri-drag-region>
      <ProjectWidget />
      {project?.isRepo && <BranchWidget />}
      <SessionsWidget />
      <div className="drag" data-tauri-drag-region />
      {project && <RunWidget />}
      <button className="tool" title={`${t("New Agent Session…")} (⌃⇧A)`} onClick={() => set({ dialog: { kind: "startAgent" } })} disabled={!project}>
        <Icon name="add" />
      </button>
      <button className="tool" title={`${t("Search Everywhere")} (⇧⇧)`} onClick={() => set({ searchOpen: "all" })} disabled={!project}>
        <Icon name="search" />
      </button>
      <button className="tool" title={`${t("Settings…")} (⌘,)`} onClick={(e) => menu(e.currentTarget.getBoundingClientRect(), gearMenu())}>
        <Icon name="settings" />
      </button>
    </div>
  );
}

function Stripe({ side }: { side: "left" | "right" }) {
  const t = useT();
  const layout = useStore((s) => s.layout);
  const active = useStore((s) => s.active);
  const isRepo = useStore((s) => !!s.project?.isRepo);
  const attention = useStore((s) => s.runs.filter((r) => r.directory === s.project?.root && (r.status === "needsInput" || r.status === "blocked")).length);
  const running = useStore((s) => s.builds.filter((b) => b.root === s.project?.root && b.state.state === "running").length);
  const changes = useStore((s) => s.git?.changes.length ?? 0);
  const hasMaven = useBuildProjects().projects.some((p) => p.tools.includes("Maven"));
  const buttons = (onSide: Side) =>
    TOOL_WINDOWS.filter((w) => sideOf(w.id) === onSide && (!w.needsRepo || isRepo) && (!w.needsMaven || hasMaven)).map((w) => {
      const open = layout.open[onSide] === w.id;
      const badge =
        w.id === "agents" && attention ? <span className="badge warn">{attention}</span>
        : (w.id === "run" || w.id === "services") && running ? <span className="badge">{running}</span>
        : w.id === "commit" && changes ? <span className="badge dot-only" /> : null;
      return (
        <button
          key={w.id}
          className={cx("stripe-btn", open && (active === onSide ? "active" : "open"))}
          title={`${t(w.title)}${w.shortcut ? ` (${w.shortcut})` : ""}`}
          aria-pressed={open}
          onClick={() => toggleToolWindow(w.id)}
        >
          <Icon name={w.icon} size={20} />
          {badge}
        </button>
      );
    });
  return (
    <nav className={`stripe ${side}`} aria-label={`${side} tool windows`}>
      {buttons(side)}
      <span className="spacer" />
      {side === "left" && buttons("bottom")}
    </nav>
  );
}

function Area({ side }: { side: Side }) {
  const id = useStore((s) => s.layout.open[side]);
  const maximized = useStore((s) => s.layout.maximized && s.active === side);
  if (!id) return null;
  const W = byId[id].view;
  return (
    <div
      className={`island area-${side}`}
      data-max={maximized || undefined}
      onMouseDown={() => get().active !== side && set({ active: side })}
      onFocus={() => get().active !== side && set({ active: side })}
    >
      <Suspense fallback={<div className="empty" />}>
        <W />
      </Suspense>
    </div>
  );
}

function GapHandle({ side }: { side: Side }) {
  const start = (e: React.MouseEvent) => {
    e.preventDefault();
    const grid = (e.currentTarget.parentElement as HTMLElement).getBoundingClientRect();
    const move = (ev: MouseEvent) => {
      const { layout } = get();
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
    document.body.style.cursor = side === "bottom" ? "row-resize" : "col-resize";
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };
  return <div className={`gap-handle g-${side}`} onMouseDown={start} role="separator" aria-orientation={side === "bottom" ? "horizontal" : "vertical"} />;
}

function StatusBar() {
  const t = useT();
  const project = useStore((s) => s.project);
  const tab = useStore((s) => s.tabs.find((x) => x.id === s.activeTab));
  const git = useStore((s) => s.git);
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
      {builds.length > 0 && (
        <button className="sb-btn" onClick={() => showToolWindow("run")}>
          <Icon name="run-play" size={14} /> {builds.map((b) => b.task.title).join(", ")}
        </button>
      )}
      {runs.length > 0 && (
        <button className="sb-btn" onClick={() => showToolWindow("chat")} title={t("Agent Chat")}>
          <Icon name="agents" size={14} /> {runs.length} {t("running")}
        </button>
      )}
      {git?.isRepo && (
        <button className="sb-btn" onClick={() => showToolWindow("git")}>
          <Icon name="branch-label" size={14} />
          {git.branch}
          {git.ahead > 0 && <span className="c-accent">↑{git.ahead}</span>}
          {git.behind > 0 && <span className="c-accent">↓{git.behind}</span>}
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

const SHORTCUTS: Record<string, ToolWindowId> = { "1": "project", "2": "agents", "0": "commit", "4": "run", "8": "services", "9": "git", "3": "find" };

function useKeymap() {
  const lastShift = useRef(0);
  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      const mod = isMac() ? e.metaKey : e.ctrlKey;
      const { project, activeTab, layout, active } = get();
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
      if (mod && e.shiftKey && e.key === "'") { e.preventDefault(); set({ layout: { ...layout, maximized: !layout.maximized } }); return; }
      if (e.shiftKey && e.key === "Escape" && active !== "editor") { e.preventDefault(); hideSide(active); return; }
      if (e.key === "Escape" && active !== "editor" && !document.querySelector(".popup, .dialog, .se")) {
        set({ active: "editor" });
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
  const searchOpen = useStore((s) => s.searchOpen);
  const settingsOpen = useStore((s) => s.settingsOpen);
  useKeymap();
  useEffect(() => {
    const focus = () => refreshGit();
    window.addEventListener("focus", focus);
    return () => window.removeEventListener("focus", focus);
  }, []);

  const px = (side: Side) => (layout.open[side] ? `${layout.size[side]}px` : "0px");
  const gap = (side: Side) => (layout.open[side] ? "var(--island-gap)" : "0px");
  const style = {
    "--tw-left": px("left"),
    "--tw-right": px("right"),
    "--tw-bottom": px("bottom"),
    "--gap-left": gap("left"),
    "--gap-right": gap("right"),
    "--gap-bottom": gap("bottom"),
  } as CSSProperties;

  return (
    <div className="workbench">
      <TitleBar />
      {project ? (
        <div className="frame">
          <Stripe side="left" />
          <div className="grid" style={style} data-maximized={layout.maximized || undefined}>
            <Area side="left" />
            {layout.open.left && <GapHandle side="left" />}
            <div className="island area-editor" data-focus-scope onMouseDown={() => get().active !== "editor" && set({ active: "editor" })}>
              <EditorArea />
            </div>
            {layout.open.right && <GapHandle side="right" />}
            <Area side="right" />
            {layout.open.bottom && <GapHandle side="bottom" />}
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
