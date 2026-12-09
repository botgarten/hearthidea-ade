import { useMemo, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { set, useStore } from "../../lib/store";
import type { BuildRunView, BuildTask } from "../../lib/ipc";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton, Split, cx } from "../../ui";
import { Console } from "../run/Console";
import { duration, rerun, runIcon, runTask, stop, useBuildProjects } from "../run/buildState";
import { useT } from "../../lib/i18n";

type Node = { task: BuildTask; run?: BuildRunView };

/**
 * Services tool window (⌘8): tree of long-running services grouped by state
 * (Running / Not Started) on the left, log and details of the selection on the right.
 */
export default function ServicesView() {
  const t = useT();
  const root = useStore((s) => s.project?.root);
  const builds = useStore((s) => s.builds);
  const selected = useStore((s) => s.activeBuild);
  const { projects, refresh } = useBuildProjects();
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [selTask, setSelTask] = useState<string | null>(null);
  const [wrap, setWrap] = useState(false);
  const [clear, setClear] = useState(0);

  const nodes: Node[] = useMemo(() => {
    const services = projects.flatMap((p) => p.tasks).filter((x) => x.kind === "service");
    return services.map((task) => ({
      task,
      run: [...builds].reverse().find((b) => b.root === root && b.task.id === task.id),
    }));
  }, [projects, builds, root]);
  const groups = [
    { id: "running", label: t("Running"), items: nodes.filter((n) => n.run?.state.state === "running") },
    { id: "finished", label: t("Finished"), items: nodes.filter((n) => n.run && n.run.state.state !== "running") },
    { id: "idle", label: t("Not Started"), items: nodes.filter((n) => !n.run) },
  ].filter((g) => g.items.length);
  const current = nodes.find((n) => (n.run && n.run.id === selected) || n.task.id === selTask) ?? groups[0]?.items[0];

  const select = (n: Node) => {
    setSelTask(n.task.id);
    if (n.run) set({ activeBuild: n.run.id });
  };
  const toggle = (id: string) => setCollapsed((c) => { const x = new Set(c); x.has(id) ? x.delete(id) : x.add(id); return x; });

  return (
    <ToolWindow id="services" title={t("Services")}>
      {!nodes.length ? (
        <Empty title={t("No services configured.")}>
          <span className="subtle">{t("Spring Boot, Node dev servers and tasks marked as service in .hearth/tasks.json appear here.")}</span>
        </Empty>
      ) : (
        <Split dir="h" initial={280} min={180} storageKey="services">
          <div className="col fill">
            <div className="toolbar" role="toolbar" aria-label={t("Services actions")}>
              <IconButton icon="run-play" size="small" tone="success" title={t("Run")} disabled={!current || current.run?.state.state === "running"} onClick={() => current && runTask(current.task)} />
              <IconButton icon="rerun" size="small" title={t("Restart")} disabled={!current?.run} onClick={() => current?.run && rerun(current.run)} />
              <IconButton icon="stop" size="small" tone="danger" title={t("Stop")} disabled={current?.run?.state.state !== "running"} onClick={() => current?.run && stop(current.run)} />
              <span className="sep" />
              <IconButton icon="expand-all" size="small" title={t("Expand All")} onClick={() => setCollapsed(new Set())} />
              <IconButton icon="collapse-all" size="small" title={t("Collapse All")} onClick={() => setCollapsed(new Set(groups.map((g) => g.id)))} />
              <IconButton icon="refresh" size="small" title={t("Refresh")} onClick={refresh} />
            </div>
            <div className="tree fill" role="tree">
              {groups.map((g) => (
                <div key={g.id} role="group">
                  <div className="tree-row" style={{ paddingLeft: 4 }} onClick={() => toggle(g.id)} role="treeitem" aria-expanded={!collapsed.has(g.id)}>
                    <Icon name={collapsed.has(g.id) ? "chevron-right" : "chevron-down"} size={14} />
                    <Icon name={g.id === "running" ? "run-play" : "services"} />
                    <span>{g.label}</span>
                    <span className="subtle small">{g.items.length}</span>
                  </div>
                  {!collapsed.has(g.id) && g.items.map((n) => (
                    <div
                      key={n.task.id}
                      role="treeitem"
                      aria-selected={current === n}
                      className={cx("tree-row", current === n && "selected")}
                      style={{ paddingLeft: 28 }}
                      onClick={() => select(n)}
                      onDoubleClick={() => (n.run?.state.state === "running" ? null : runTask(n.task))}
                    >
                      <Icon name={runIcon(n.run)} />
                      <span className="ellipsis">{n.task.title}</span>
                      {n.task.project && <span className="subtle small">[{n.task.project}]</span>}
                      {n.run?.port && n.run.state.state === "running" && (
                        <a className="small" onClick={(e) => { e.stopPropagation(); openUrl(`http://localhost:${n.run!.port}`); }}>:{n.run.port}</a>
                      )}
                      {n.run?.health === 0 && n.run.state.state === "running" && <Icon name="warning" size={14} title={t("Health check failing")} />}
                    </div>
                  ))}
                </div>
              ))}
            </div>
          </div>
          <div className="col fill">
            {!current ? <Empty title={t("Select a service")} /> : (
              <>
                <div className="toolbar" style={{ borderBottom: "1px solid var(--border)" }}>
                  <Icon name={runIcon(current.run)} />
                  <span style={{ fontWeight: 600 }}>{current.task.title}</span>
                  {current.run && <span className="subtle small">{current.run.state.state} · {duration(current.run)}</span>}
                  {current.run?.port && <span className="chip">localhost:{current.run.port}</span>}
                  {current.run?.health != null && current.run.state.state === "running" && (
                    <span className={cx("chip", current.run.health >= 200 && current.run.health < 400 ? "success" : "warning")} title={t("Health check")}>
                      {current.run.health === 0 ? t("Down") : `HTTP ${current.run.health}`}
                    </span>
                  )}
                  <span className="grow" />
                  <IconButton icon="soft-wrap" size="small" title={t("Soft-Wrap")} pressed={wrap} onClick={() => setWrap(!wrap)} />
                  <IconButton icon="delete" size="small" title={t("Clear All")} onClick={() => setClear((c) => c + 1)} />
                  {current.run?.port && <IconButton icon="web" size="small" title={t("Open in Browser")} onClick={() => openUrl(`http://localhost:${current.run!.port}`)} />}
                </div>
                {current.run?.note && <div className="banner warning"><Icon name="warning" /><span className="grow">{current.run.note}</span></div>}
                {current.run ? (
                  <Console runId={current.run.id} wrap={wrap} follow clearTick={clear} />
                ) : (
                  <Empty title={t("Not started")}>
                    <span className="mono small subtle">{current.task.script ?? current.task.argv.join(" ")}</span>
                    <button className="btn primary" style={{ marginTop: 8 }} onClick={() => runTask(current.task)}>{t("Run")}</button>
                  </Empty>
                )}
              </>
            )}
          </div>
        </Split>
      )}
    </ToolWindow>
  );
}
