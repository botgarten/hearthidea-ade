import { useStore } from "../../lib/store";
import { Icon, IconButton, usePopup, cx } from "../../ui";
import { useBuildProjects, runTask, stop, lastProfile, rememberProfile } from "./buildState";
import type { BuildTask } from "../../lib/ipc";
import { useT } from "../../lib/i18n";
import { useState } from "react";
import { debugTask } from "../debug/debugState";

const TOOL_ICON = { Maven: "file-maven", Gradle: "file-gradle", Node: "file-npm", Go: "file-go", Make: "file-makefile", Custom: "build-task" } as const;

/** IDEA's run widget: configuration chooser, Run and Stop in the main toolbar. */
export function RunWidget() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const { projects, refresh } = useBuildProjects();
  const builds = useStore((s) => s.builds);
  const [selId, setSelId] = useState<string | null>(() => localStorage.getItem(`hearth2:lastTask:${root}`));
  const { open } = usePopup();
  const tasks = projects.flatMap((p) => p.tasks);
  const selected = tasks.find((x) => x.id === selId) ?? tasks.find((x) => x.kind === "service") ?? tasks[0];
  const running = builds.find((b) => b.root === root && b.task.id === selected?.id && b.state.state === "running");
  const anyRunning = builds.filter((b) => b.root === root && b.state.state === "running");

  const choose = (e: React.MouseEvent) => {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    open({
      x: r.left,
      y: r.bottom + 4,
      minWidth: 320,
      content: (close) => <Chooser projects={projects} selected={selected} onPick={(task, profile) => { setSelId(task.id); rememberProfile(task.id, profile); close(); }} onRun={(task, profile) => { setSelId(task.id); close(); runTask(task, profile); }} onDebug={(task) => { setSelId(task.id); close(); debugTask(task); }} onRefresh={refresh} />,
    });
  };
  if (!tasks.length) {
    return (
      <button className="widget" onClick={choose} title={t("Run configurations")}>
        <Icon name="build-task" />
        <span className="w-text muted">{t("No run configurations")}</span>
        <Icon name="chevron-down" className="chev" />
      </button>
    );
  }
  return (
    <div className="run-widget">
      <button className="widget" onClick={choose} title={selected?.argv.join(" ") || selected?.script || ""}>
        <Icon name={selected ? TOOL_ICON[selected.tool] : "build-task"} />
        <span className="w-text">{selected?.title}{selected?.project ? ` [${selected.project}]` : ""}</span>
        {selected && lastProfile(selected.id) && <span className="chip">-P{lastProfile(selected.id)}</span>}
        <Icon name="chevron-down" className="chev" />
      </button>
      {running ? (
        <IconButton className="rerun" icon="rerun" title={`${t("Rerun")} '${selected?.title}'`} shortcut="⌃R" onClick={() => selected && (stop(running), setTimeout(() => runTask(selected), 600))} />
      ) : (
        <IconButton className="run" icon="run-play" title={`${t("Run")} '${selected?.title}'`} shortcut="⌃R" onClick={() => selected && runTask(selected)} />
      )}
      {selected?.debuggable && (
        <IconButton className="debug" icon="debug" title={`${t("Debug")} '${selected.title}'`} disabled={!!running} onClick={() => debugTask(selected)} />
      )}
      <IconButton className={cx(anyRunning.length > 0 && "stop")} icon="stop" title={t("Stop")} shortcut="⌘F2" disabled={!anyRunning.length} onClick={() => (running ? stop(running) : anyRunning.forEach(stop))} />
    </div>
  );
}

function Chooser({ projects, selected, onPick, onRun, onDebug, onRefresh }: {
  projects: ReturnType<typeof useBuildProjects>["projects"]; selected?: BuildTask;
  onPick: (t: BuildTask, profile?: string) => void; onRun: (t: BuildTask, profile?: string) => void; onDebug: (t: BuildTask) => void; onRefresh: () => void;
}) {
  const t = useT();
  const [q, setQ] = useState("");
  const [active, setActive] = useState(0);
  const flat = projects.flatMap((p) => p.tasks.filter((x) => !q || `${x.title} ${x.project} ${x.tool}`.toLowerCase().includes(q.toLowerCase())).map((task) => ({ task, project: p })));
  return (
    <div style={{ width: 380 }}>
      <div style={{ padding: "2px 8px 6px" }}>
        <div className="search-field">
          <Icon name="search" />
          <input
            autoFocus
            placeholder={t("Run configurations")}
            value={q}
            onChange={(e) => { setQ(e.target.value); setActive(0); }}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") { e.preventDefault(); setActive((a) => Math.min(flat.length - 1, a + 1)); }
              if (e.key === "ArrowUp") { e.preventDefault(); setActive((a) => Math.max(0, a - 1)); }
              if (e.key === "Enter" && flat[active]) onRun(flat[active].task);
            }}
          />
          <IconButton icon="refresh" title={t("Refresh")} size="small" onClick={onRefresh} />
        </div>
      </div>
      <div style={{ maxHeight: 420, overflow: "auto" }}>
        {projects.map((p) => {
          const rows = flat.filter((f) => f.project === p);
          if (!rows.length) return null;
          return (
            <div key={p.path || "."}>
              <div className="menu-header">{p.name}{p.path ? ` · ${p.path}` : ""}</div>
              {rows.map(({ task }) => {
                const i = flat.findIndex((f) => f.task === task);
                return (
                  <div key={task.id} className={cx("menu-item", i === active && "active")} onMouseEnter={() => setActive(i)} onClick={() => onPick(task)} title={task.script ?? task.argv.join(" ")}>
                    <Icon name={task.kind === "service" ? "services" : TOOL_ICON[task.tool]} />
                    <span className="ellipsis" style={{ fontWeight: task.id === selected?.id ? 600 : 400 }}>{task.title}</span>
                    {task.port && <span className="subtle small">:{task.port}</span>}
                    <span className="grow" />
                    <IconButton icon="run-play" tone="success" size="small" title={t("Run")} onClick={(e) => { e.stopPropagation(); onRun(task); }} />
                    {task.debuggable && <IconButton icon="debug" size="small" title={t("Debug")} onClick={(e) => { e.stopPropagation(); onDebug(task); }} />}
                  </div>
                );
              })}
              {p.profiles.length > 0 && rows.some((r) => r.task.acceptsProfile) && selected?.acceptsProfile && rows.some((r) => r.task.id === selected.id) && (
                <div className="menu-item" style={{ gap: 6 }} onClick={(e) => e.stopPropagation()}>
                  <span className="subtle small">{t("Maven profile")}</span>
                  <select className="select" style={{ height: 22 }} defaultValue={lastProfile(selected.id) ?? ""} onChange={(e) => onPick(selected, e.target.value || undefined)}>
                    <option value="">{t("(none)")}</option>
                    {p.profiles.map((pr) => <option key={pr} value={pr}>{pr}</option>)}
                  </select>
                </div>
              )}
            </div>
          );
        })}
        {!flat.length && <div className="menu-header">{t("No tasks found. Add them in .hearth/tasks.json.")}</div>}
      </div>
    </div>
  );
}
