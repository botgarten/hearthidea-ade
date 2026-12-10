import { useEffect, useMemo, useState, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { set, useStore } from "../../lib/store";
import { api, type BuildRunView, type BuildTask, type ContainerEngine, type ContainerInfo } from "../../lib/ipc";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Button, Empty, Icon, IconButton, Split, cx, type IconName } from "../../ui";
import { Console, LogText } from "../run/Console";
import { duration, rerun, runIcon, runTask, stop, useBuildProjects } from "../run/buildState";
import { useT } from "../../lib/i18n";
import { debugTask } from "../debug/debugState";
import { containerAction, createLimaDocker, isRunning, startEngine, useContainers } from "./containers";
import type { NewContainerData } from "./NewContainerDialog";

type Node = { task: BuildTask; run?: BuildRunView };
type Sel = { kind: "task"; id: string } | { kind: "engine"; id: string } | { kind: "container"; engine: string; id: string };

const containerIcon = (c: ContainerInfo): IconName => (isRunning(c) ? "run-play" : c.state === "created" ? "services" : "stop");

/**
 * Services tool window (⌘8): long-running services grouped by state (Running / Finished /
 * Not Started) and the containers of every engine found (Docker, Lima, Colima, OrbStack) on
 * the left, log and details of the selection on the right.
 */
export default function ServicesView() {
  const t = useT();
  const root = useStore((s) => s.project?.root);
  const builds = useStore((s) => s.builds);
  const selected = useStore((s) => s.activeBuild);
  const { projects, refresh } = useBuildProjects();
  const docker = useContainers();
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [sel, setSel] = useState<Sel | null>(null);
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

  const engine = sel?.kind === "engine" ? docker.engines.find((e) => e.id === sel.id) : undefined;
  const container = sel?.kind === "container" ? docker.containers[sel.engine]?.find((c) => c.id === sel.id) : undefined;
  const task = sel?.kind === "task" || !sel
    ? nodes.find((n) => (sel ? n.task.id === sel.id : n.run && n.run.id === selected)) ?? (!sel ? groups[0]?.items[0] : undefined)
    : undefined;

  const selectTask = (n: Node) => {
    setSel({ kind: "task", id: n.task.id });
    if (n.run) set({ activeBuild: n.run.id });
  };
  const toggle = (id: string) => setCollapsed((c) => { const x = new Set(c); x.has(id) ? x.delete(id) : x.add(id); return x; });
  const reload = () => { refresh(); docker.refresh(); };
  const newContainer = () => set({ dialog: { kind: "newContainer", data: { engines: docker.engines, engine: sel?.kind === "container" ? sel.engine : engine?.id, onCreated: docker.refresh } satisfies NewContainerData } });
  const engineOf = sel?.kind === "container" ? sel.engine : "";

  // Toolbar actions follow the selection: a service task, a container or a stopped Lima VM.
  const canRun = task ? task.run?.state.state !== "running" : container ? !isRunning(container) : !!engine?.canStart;
  const run = () => {
    if (task) runTask(task.task);
    else if (container) containerAction(engineOf, container, "start", docker.refresh);
    else if (engine?.canStart) startEngine(engine, docker.refresh);
  };
  const canRestart = task ? !!task.run : !!container && isRunning(container);
  const restart = () => (task?.run ? rerun(task.run) : container && containerAction(engineOf, container, "restart", docker.refresh));
  const canStop = task ? task.run?.state.state === "running" : !!container && isRunning(container);
  const doStop = () => (task?.run ? stop(task.run) : container && containerAction(engineOf, container, "stop", docker.refresh));

  const row = (key: string, depth: number, selectedRow: boolean, onClick: () => void, children: ReactNode, onDoubleClick?: () => void) => (
    <div key={key} role="treeitem" aria-selected={selectedRow} className={cx("tree-row", selectedRow && "selected")} style={{ paddingLeft: 4 + depth * 24 }} onClick={onClick} onDoubleClick={onDoubleClick}>
      {children}
    </div>
  );
  const groupRow = (id: string, icon: IconName, label: string, count: number | string) => (
    <div className="tree-row" style={{ paddingLeft: 4 }} onClick={() => toggle(id)} role="treeitem" aria-expanded={!collapsed.has(id)}>
      <Icon name={collapsed.has(id) ? "chevron-right" : "chevron-down"} size={14} />
      <Icon name={icon} />
      <span>{label}</span>
      <span className="subtle small">{count}</span>
    </div>
  );
  const portLink = (port: number) => (
    <a key={port} className="small" onClick={(e) => { e.stopPropagation(); openUrl(`http://localhost:${port}`); }}>:{port}</a>
  );

  const containerCount = Object.values(docker.containers).reduce((n, l) => n + l.length, 0);

  return (
    <ToolWindow id="services" title={t("Services")}>
      <Split dir="h" initial={280} min={180} storageKey="services">
        <div className="col fill">
          <div className="toolbar" role="toolbar" aria-label={t("Services actions")}>
            <IconButton icon="run-play" size="small" tone="success" title={engine?.canStart ? t("Start VM") : t("Run")} disabled={!canRun} onClick={run} />
            {task?.task.debuggable && <IconButton icon="debug" size="small" title={t("Debug")} disabled={task.run?.state.state === "running"} onClick={() => debugTask(task.task)} />}
            <IconButton icon="rerun" size="small" title={t("Restart")} disabled={!canRestart} onClick={restart} />
            <IconButton icon="stop" size="small" tone="danger" title={t("Stop")} disabled={!canStop} onClick={doStop} />
            <span className="sep" />
            <IconButton icon="add" size="small" title={t("New Container…")} disabled={!docker.engines.some((e) => e.running)} onClick={newContainer} />
            <IconButton icon="delete" size="small" title={t("Remove Container")} disabled={!container} onClick={() => container && containerAction(engineOf, container, "remove", () => { setSel(null); docker.refresh(); })} />
            <span className="sep" />
            <IconButton icon="expand-all" size="small" title={t("Expand All")} onClick={() => setCollapsed(new Set())} />
            <IconButton icon="collapse-all" size="small" title={t("Collapse All")} onClick={() => setCollapsed(new Set([...groups.map((g) => g.id), "docker", ...docker.engines.map((e) => e.id)]))} />
            <IconButton icon="refresh" size="small" title={t("Refresh")} onClick={reload} />
          </div>
          <div className="tree fill" role="tree">
            {groups.map((g) => (
              <div key={g.id} role="group">
                {groupRow(g.id, g.id === "running" ? "run-play" : "services", g.label, g.items.length)}
                {!collapsed.has(g.id) && g.items.map((n) => row(n.task.id, 1, task === n, () => selectTask(n), <>
                  <Icon name={runIcon(n.run)} />
                  <span className="ellipsis">{n.task.title}</span>
                  {n.task.project && <span className="subtle small">[{n.task.project}]</span>}
                  {n.run?.port && n.run.state.state === "running" && portLink(n.run.port)}
                  {n.run?.health === 0 && n.run.state.state === "running" && <Icon name="warning" size={14} title={t("Health check failing")} />}
                </>, () => (n.run?.state.state === "running" ? null : runTask(n.task))))}
              </div>
            ))}
            <div role="group">
              {groupRow("docker", "file-docker", "Docker", docker.loaded ? containerCount : "…")}
              {!collapsed.has("docker") && (
                docker.loaded && !docker.engines.length ? (
                  <div className="tree-row subtle small" style={{ paddingLeft: 28 }}>{t("No container engine found")}</div>
                ) : docker.engines.map((e) => {
                  const list = docker.containers[e.id] ?? [];
                  return (
                    <div key={e.id} role="group">
                      {row(e.id, 1, sel?.kind === "engine" && sel.id === e.id, () => setSel({ kind: "engine", id: e.id }), <>
                        <span style={{ display: "inline-flex", width: 14, visibility: list.length ? "visible" : "hidden" }} onClick={(ev) => { ev.stopPropagation(); toggle(e.id); }}><Icon name={collapsed.has(e.id) ? "chevron-right" : "chevron-down"} size={14} /></span>
                        <Icon name="file-docker" />
                        <span className={cx("ellipsis", !e.running && "muted")}>{e.name}</span>
                        <span className="subtle small">{e.running ? (docker.errors[e.id] ? t("error") : list.length) : t("stopped")}</span>
                      </>, () => toggle(e.id))}
                      {!collapsed.has(e.id) && list.map((c) => row(`${e.id}/${c.id}`, 2, sel?.kind === "container" && sel.engine === e.id && sel.id === c.id, () => setSel({ kind: "container", engine: e.id, id: c.id }), <>
                        <Icon name={containerIcon(c)} />
                        <span className={cx("ellipsis", !isRunning(c) && "muted")}>{c.name}</span>
                        {c.compose && <span className="subtle small">[{c.compose}]</span>}
                        {isRunning(c) && c.hostPorts.slice(0, 2).map(portLink)}
                      </>, () => !isRunning(c) && containerAction(e.id, c, "start", docker.refresh)))}
                    </div>
                  );
                })
              )}
            </div>
          </div>
        </div>
        <div className="col fill">
          {container ? (
            <ContainerPane engine={engineOf} c={container} wrap={wrap} setWrap={setWrap} />
          ) : engine ? (
            <EnginePane e={engine} error={docker.errors[engine.id]} count={docker.containers[engine.id]?.length ?? 0} offerLima={docker.limaInstalled && !docker.engines.some((x) => x.kind === "lima" || x.name.startsWith("Lima"))} onNew={newContainer} onStarted={docker.refresh} />
          ) : task ? (
            <>
              <div className="toolbar" style={{ borderBottom: "1px solid var(--border)" }}>
                <Icon name={runIcon(task.run)} />
                <span style={{ fontWeight: 600 }}>{task.task.title}</span>
                {task.run && <span className="subtle small">{task.run.state.state} · {duration(task.run)}</span>}
                {task.run?.port && <span className="chip">localhost:{task.run.port}</span>}
                {task.run?.health != null && task.run.state.state === "running" && (
                  <span className={cx("chip", task.run.health >= 200 && task.run.health < 400 ? "success" : "warning")} title={t("Health check")}>
                    {task.run.health === 0 ? t("Down") : `HTTP ${task.run.health}`}
                  </span>
                )}
                <span className="grow" />
                <IconButton icon="soft-wrap" size="small" title={t("Soft-Wrap")} pressed={wrap} onClick={() => setWrap(!wrap)} />
                <IconButton icon="delete" size="small" title={t("Clear All")} onClick={() => setClear((c) => c + 1)} />
                {task.run?.port && <IconButton icon="web" size="small" title={t("Open in Browser")} onClick={() => openUrl(`http://localhost:${task.run!.port}`)} />}
              </div>
              {task.run?.note && <div className="banner warning"><Icon name="warning" /><span className="grow">{task.run.note}</span></div>}
              {task.run ? (
                <Console runId={task.run.id} wrap={wrap} follow clearTick={clear} />
              ) : (
                <Empty title={t("Not started")}>
                  <span className="mono small subtle">{task.task.script ?? task.task.argv.join(" ")}</span>
                  <button className="btn primary" style={{ marginTop: 8 }} onClick={() => runTask(task.task)}>{t("Run")}</button>
                </Empty>
              )}
            </>
          ) : !nodes.length && docker.loaded && !docker.engines.length ? (
            <Empty title={t("No services or containers")}>
              <span className="subtle">{t("Spring Boot, Node dev servers and tasks marked as service in .hearth/tasks.json appear here, as do the containers of Docker, Lima, Colima and OrbStack.")}</span>
              {docker.limaInstalled && <Button variant="primary" onClick={() => createLimaDocker(docker.refresh)}>{t("Create Lima VM with Docker")}</Button>}
            </Empty>
          ) : (
            <Empty title={t("Select a service or container")} />
          )}
        </div>
      </Split>
    </ToolWindow>
  );
}

function EnginePane({ e, error, count, offerLima, onNew, onStarted }: { e: ContainerEngine; error?: string; count: number; offerLima: boolean; onNew: () => void; onStarted: () => void }) {
  const t = useT();
  return (
    <>
      <div className="toolbar" style={{ borderBottom: "1px solid var(--border)" }}>
        <Icon name="file-docker" />
        <span style={{ fontWeight: 600 }}>{e.name}</span>
        <span className="subtle small">{e.running ? `${count} ${t("containers")}` : t("stopped")}</span>
      </div>
      {error && <div className="banner error"><Icon name="error" /><span className="grow selectable">{error}</span></div>}
      <Empty title={t(e.detail)}>
        {e.kind === "lima" && e.running && <span className="subtle small">{t("This VM runs containerd; HearthIDEA uses nerdctl inside it.")}</span>}
        {e.canStart && <Button variant="primary" onClick={() => startEngine(e, onStarted)}>{t("Start VM")}</Button>}
        {e.running && <Button onClick={onNew}>{t("New Container…")}</Button>}
        {!e.running && !e.canStart && <span className="subtle small">{t("Start the engine (e.g. Docker Desktop) and refresh.")}</span>}
        {!e.running && offerLima && <Button onClick={() => createLimaDocker(onStarted)}>{t("Create Lima VM with Docker")}</Button>}
      </Empty>
    </>
  );
}

function ContainerPane({ engine, c, wrap, setWrap }: { engine: string; c: ContainerInfo; wrap: boolean; setWrap: (v: boolean) => void }) {
  const t = useT();
  const [logs, setLogs] = useState("");
  const running = isRunning(c);
  useEffect(() => {
    let alive = true;
    const load = () => api.dockerLogs(engine, c.id, 2000).then((l) => alive && setLogs(l), () => {});
    setLogs("");
    load();
    const timer = running ? setInterval(load, 2000) : undefined;
    return () => { alive = false; clearInterval(timer); };
  }, [engine, c.id, running]);
  return (
    <>
      <div className="toolbar" style={{ borderBottom: "1px solid var(--border)" }}>
        <Icon name={containerIcon(c)} />
        <span style={{ fontWeight: 600, flexShrink: 0, maxWidth: "60%" }} className="ellipsis">{c.name}</span>
        <span className="subtle small ellipsis">{c.status}</span>
        {c.hostPorts.map((p) => <span key={p} className="chip button" onClick={() => openUrl(`http://localhost:${p}`)}>localhost:{p}</span>)}
        <span className="grow" />
        <IconButton icon="soft-wrap" size="small" title={t("Soft-Wrap")} pressed={wrap} onClick={() => setWrap(!wrap)} />
        {c.hostPorts[0] && <IconButton icon="web" size="small" title={t("Open in Browser")} onClick={() => openUrl(`http://localhost:${c.hostPorts[0]}`)} />}
      </div>
      <div className="row small subtle selectable" style={{ padding: "4px 12px", gap: 12, flexWrap: "wrap", borderBottom: "1px solid var(--border)" }}>
        <span>{t("Image")}: <span className="mono">{c.image}</span></span>
        <span>ID: <span className="mono">{c.id}</span></span>
        {c.ports && <span>{t("Ports")}: <span className="mono">{c.ports}</span></span>}
        {c.command && <span className="ellipsis">{t("Command")}: <span className="mono">{c.command}</span></span>}
      </div>
      {logs ? <LogText text={logs} wrap={wrap} follow={false} /> : <Empty title={t("No log output")} />}
    </>
  );
}
