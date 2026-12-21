import { useEffect, useState } from "react";
import { api, type RunView } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { attempt, openAgentTab, closeTab } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton, agentIcon, cx, useMenu, type IconName } from "../../ui";
import { inputDialog, confirmDialog } from "../../lib/prompt";
import { dotClass, statusLabel, turnTime } from "./status";
import { useT } from "../../lib/i18n";

type Tab = "sessions" | "overview";

function useNow(active: boolean) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!active) return;
    const i = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(i);
  }, [active]);
  return now;
}

export function useRunMenu() {
  const t = useT();
  const menu = useMenu();
  return (e: React.MouseEvent, r: RunView) =>
    menu(e, [
      { label: t("Open"), icon: "open-in-tool-window", run: () => openAgentTab(r) },
      { label: t("Rename…"), icon: "edit", run: async () => { const v = await inputDialog(t("Rename Session"), { value: r.title, ok: t("Rename") }); if (v) api.agentRename(r.id, v); } },
      { separator: true },
      r.isRunning
        ? { label: t("Stop"), icon: "stop", run: () => api.agentStop(r.id) }
        : { label: t("Resume"), icon: "resume", run: () => attempt(() => api.agentResume(r.id)) },
      {
        label: t("Remove"), icon: "delete", run: async () => {
          if (r.isRunning && !(await confirmDialog(t("Remove Session"), t("The session is still running. Stop and remove it?"), { ok: t("Remove"), danger: true }))) return;
          await api.agentRemove(r.id);
          closeTab(`agent:${r.id}`);
        },
      },
    ]);
}

function SessionRow({ r, now, selected }: { r: RunView; now: number; selected: boolean }) {
  const runMenu = useRunMenu();
  return (
    <div
      role="option"
      aria-selected={selected}
      className={cx("agent-row", selected && "selected", (r.status === "needsInput" || r.status === "blocked") && "attention")}
      onClick={() => openAgentTab(r)}
      onContextMenu={(e) => runMenu(e, r)}
    >
      <Icon name={agentIcon(r.kind)} size={20} />
      <div className="col grow">
        <div className="row">
          <span className="ellipsis" style={{ fontWeight: 500 }}>{r.title || r.kindName}</span>
          {!r.sandboxed && <Icon name="warning" size={12} title="No sandbox" />}
        </div>
        <div className="row small subtle">
          <span className={`dot ${dotClass(r)}`} />
          <span>{statusLabel(r.status)}</span>
          {turnTime(r, now) && <span>· {turnTime(r, now)}</span>}
          {r.detail && <span className="ellipsis">· {r.detail}</span>}
        </div>
      </div>
      {r.progress != null && r.status === "running" && <span className="small subtle">{Math.round(r.progress * 100)}%</span>}
    </div>
  );
}

type Bucket = "attention" | "running" | "done" | "idle" | "ended";
const BUCKETS: { id: Bucket; label: string; icon: IconName }[] = [
  { id: "attention", label: "Needs you", icon: "warning" },
  { id: "running", label: "Working", icon: "run-play" },
  { id: "done", label: "Done", icon: "test-passed" },
  { id: "idle", label: "Idle", icon: "test-pending" },
  { id: "ended", label: "Ended", icon: "stop" },
];
const bucketOf = (r: RunView): Bucket =>
  !r.isRunning ? "ended" : r.status === "needsInput" || r.status === "blocked" ? "attention" : r.status === "running" ? "running" : r.status === "done" ? "done" : "idle";

/** One session in the overview: status pill, what it does right now, timer and quick actions. */
function OverviewRow({ r, now, selected, workspace }: { r: RunView; now: number; selected: boolean; workspace?: boolean }) {
  const t = useT();
  const runMenu = useRunMenu();
  const b = bucketOf(r);
  return (
    <div className={cx("ov-row", `b-${b}`, selected && "selected")} onClick={() => openAgentTab(r)} onContextMenu={(e) => runMenu(e, r)}>
      <Icon name={agentIcon(r.kind)} />
      <div className="ov-main">
        <div className="ov-title">
          <span className="ellipsis">{r.title || r.kindName}</span>
          {!r.sandboxed && <Icon name="warning" size={12} title={t("No sandbox")} />}
          <span className="ov-time">{turnTime(r, now)}</span>
        </div>
        <div className="ov-meta">
          <span className={cx("ov-pill", `b-${b}`)}>{statusLabel(r.status)}</span>
          {workspace && <span className="ov-wslabel"><Icon name="folder" size={12} />{r.folderName || r.directory.split("/").pop()}</span>}
          <span className="ov-detail ellipsis">{r.error ?? r.detail ?? r.kindName}</span>
        </div>
        {r.progress != null && b === "running" && <div className="coverage-bar ov-progress"><span style={{ width: `${Math.round(r.progress * 100)}%` }} /></div>}
      </div>
      <span className="ov-actions" onClick={(e) => e.stopPropagation()}>
        {b === "attention" && <button className="btn small primary" onClick={() => openAgentTab(r)}>{t("Reply")}</button>}
        {b === "done" && <IconButton icon="checkmark" size="small" title={t("Mark as seen")} onClick={() => api.agentAcknowledge(r.id)} />}
        {r.isRunning
          ? <IconButton icon="stop" size="small" title={t("Stop")} onClick={() => api.agentStop(r.id)} />
          : <IconButton icon="resume" size="small" title={t("Resume")} onClick={() => attempt(() => api.agentResume(r.id))} />}
      </span>
    </div>
  );
}

/**
 * Overview: a status summary that doubles as filter, then one card per workspace with its
 * sessions — "needs you" first, so it is clear where to go next and in which project.
 */
/** Collapsible section header; the open state survives reloads. */
function useCollapsed(key: string, initial = false): [boolean, () => void] {
  const k = `hearth2:ov:${key}`;
  const [c, setC] = useState(() => (localStorage.getItem(k) ?? (initial ? "1" : "0")) === "1");
  return [c, () => setC((v) => { localStorage.setItem(k, v ? "0" : "1"); return !v; })];
}

function OvSection({ id, title, count, tone, children, extra }: { id: string; title: string; count: number; tone?: string; children: React.ReactNode; extra?: React.ReactNode }) {
  const [collapsed, toggle] = useCollapsed(id);
  return (
    <section className={cx("ov-section", collapsed && "collapsed")}>
      <button className="ov-section-head" onClick={toggle} aria-expanded={!collapsed}>
        <Icon name={collapsed ? "chevron-right" : "chevron-down"} />
        <span className="ov-section-title">{title}</span>
        <span className={cx("ov-count", tone)}>{count}</span>
        <span className="grow" />
        {extra}
      </button>
      {!collapsed && children}
    </section>
  );
}

function WorkspaceCard({ dir, list, root, now, selectedRun }: { dir: string; list: RunView[]; root?: string; now: number; selectedRun: string | null }) {
  const t = useT();
  const [collapsed, toggle] = useCollapsed(`ws:${dir}`);
  const waiting = list.filter((r) => bucketOf(r) === "attention").length;
  const active = list.filter((r) => bucketOf(r) === "running").length;
  return (
    <section className={cx("ov-card", waiting > 0 && "attention")}>
      <header onClick={toggle} aria-expanded={!collapsed}>
        <Icon name={collapsed ? "chevron-right" : "chevron-down"} />
        <Icon name="folder" />
        <span className="ov-ws">{list[0].folderName || dir.split("/").pop()}</span>
        {dir === root && <span className="chip">{t("current")}</span>}
        <span className="grow" />
        {waiting > 0 && <span className="ov-pill b-attention">{waiting} {t("waiting")}</span>}
        {active > 0 && <span className="ov-pill b-running">{active} {t("working")}</span>}
        <span className="subtle small">{list.length} {list.length === 1 ? t("session") : t("sessions")}</span>
      </header>
      {!collapsed && list.map((r) => <OverviewRow key={r.id} r={r} now={now} selected={selectedRun === r.id} />)}
    </section>
  );
}

export function Overview({ runs, root, now, selectedRun }: { runs: RunView[]; root?: string; now: number; selectedRun: string | null }) {
  const t = useT();
  const [filter, setFilter] = useState<Bucket | null>(null);
  const order: Record<Bucket, number> = { attention: 0, running: 1, done: 2, idle: 3, ended: 4 };
  const counts = Object.fromEntries(BUCKETS.map((b) => [b.id, runs.filter((r) => bucketOf(r) === b.id).length])) as Record<Bucket, number>;
  const shown = runs.filter((r) => !filter || bucketOf(r) === filter).sort((a, b) => order[bucketOf(a)] - order[bucketOf(b)] || b.updated - a.updated);
  // Across all projects: whoever needs you first, then whoever is working (longest-running first).
  const live = runs.filter((r) => ["attention", "running"].includes(bucketOf(r)))
    .sort((a, b) => order[bucketOf(a)] - order[bucketOf(b)] || (a.clock.turnStarted ?? a.updated) - (b.clock.turnStarted ?? b.updated));
  const dirs = [...new Set(shown.map((r) => r.directory))].sort((a, b) => {
    const wa = Math.min(...shown.filter((r) => r.directory === a).map((r) => order[bucketOf(r)]));
    const wb = Math.min(...shown.filter((r) => r.directory === b).map((r) => order[bucketOf(r)]));
    return wa - wb || (a === root ? -1 : b === root ? 1 : a.localeCompare(b));
  });
  return (
    <div className="overview">
      <div className="ov-summary">
        {BUCKETS.map((b) => (
          <button key={b.id} className={cx("ov-stat", `b-${b.id}`, filter === b.id && "on", !counts[b.id] && "zero")} onClick={() => setFilter(filter === b.id ? null : b.id)}>
            <span className="ov-count">{counts[b.id]}</span>
            <span>{t(b.label)}</span>
          </button>
        ))}
      </div>
      <OvSection id="active" title={t("Active & waiting")} count={live.length} tone={live.some((r) => bucketOf(r) === "attention") ? "warn" : "run"}>
        {live.length ? (
          <div className="ov-card ov-live">
            {live.map((r) => <OverviewRow key={r.id} r={r} now={now} selected={selectedRun === r.id} workspace />)}
          </div>
        ) : <div className="ov-none">{t("No agent is working or waiting right now.")}</div>}
      </OvSection>
      <OvSection id="projects" title={t("By project")} count={dirs.length}>
        <div className="ov-grid">
          {dirs.map((dir) => <WorkspaceCard key={dir} dir={dir} list={shown.filter((r) => r.directory === dir)} root={root} now={now} selectedRun={selectedRun} />)}
          {!dirs.length && <Empty title={t("No sessions with this status")} />}
        </div>
      </OvSection>
    </div>
  );
}

/** Agents tool window: all sessions as an overview by workspace and status, or as a plain list. */
export default function AgentsView() {
  const t = useT();
  const root = useStore((s) => s.project?.root);
  const allRuns = useStore((s) => s.runs);
  const selectedRun = useStore((s) => s.selectedRun);
  const [scope, setScope] = useState<"project" | "all">("all");
  const [tab, setTab] = useState<Tab>(() => (localStorage.getItem("hearth2:agentsTab") === "sessions" ? "sessions" : "overview"));
  const runs = allRuns.filter((r) => r.purpose === "session" && (scope === "all" || r.directory === root)).sort((a, b) => b.updated - a.updated);
  const now = useNow(runs.some((r) => r.status === "running"));
  const change = (x: Tab) => { setTab(x); localStorage.setItem("hearth2:agentsTab", x); };
  const actions = (
    <>
      <IconButton icon="add" title={t("New Agent Session…")} shortcut="⌃⇧A" onClick={() => set({ dialog: { kind: "startAgent" } })} />
      <IconButton icon="filter" title={scope === "all" ? t("Show This Project Only") : t("Show All Projects")} pressed={scope === "all"} onClick={() => setScope(scope === "all" ? "project" : "all")} />
    </>
  );
  return (
    <ToolWindow id="agents" title={t("Agents")} actions={actions} tabs={{ items: [{ id: "overview" as Tab, label: t("Overview") }, { id: "sessions" as Tab, label: t("Sessions") }], value: tab, onChange: change }}>
      {!runs.length ? (
        <Empty title={t("No agent sessions")}>
          <span className="subtle">{t("Claude Code, Codex, Copilot, Gemini and OpenCode run in the nono sandbox.")}</span>
          <button className="btn primary" style={{ marginTop: 8 }} onClick={() => set({ dialog: { kind: "startAgent" } })}>{t("New Agent Session…")}</button>
        </Empty>
      ) : tab === "sessions" ? (
        <div className="tree" role="listbox">
          {[...new Set(runs.map((r) => r.directory))].sort((a, b) => (a === root ? -1 : b === root ? 1 : a.localeCompare(b))).map((dir) => (
            <div key={dir} role="group">
              {scope === "all" && (
                <div className="switcher-group" style={{ padding: "8px 8px 2px" }}>
                  <Icon name="folder" size={14} />
                  <span>{dir.split("/").pop()}</span>
                  {dir === root && <span className="chip" style={{ height: 16 }}>{t("current")}</span>}
                </div>
              )}
              {runs.filter((r) => r.directory === dir).map((r) => <SessionRow key={r.id} r={r} now={now} selected={selectedRun === r.id} />)}
            </div>
          ))}
        </div>
      ) : (
        <Overview runs={runs} root={root} now={now} selectedRun={selectedRun} />
      )}
    </ToolWindow>
  );
}
