import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

import { set, useStore } from "../../lib/store";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton } from "../../ui";
import { Console } from "./Console";
import { duration, rerun, runIcon, stop } from "./buildState";
import { useT } from "../../lib/i18n";

/**
 * Run tool window (⌘4): one content tab per run, the action rail on the left
 * (Rerun, Stop | Soft-Wrap, Scroll to the End, Clear All) and the console — as in IDEA.
 */
export default function RunView() {
  const t = useT();
  const runs = useStore((s) => s.builds.filter((b) => b.root === s.project?.root && b.task.kind === "task"));
  const active = useStore((s) => s.activeBuild);
  const [closed, setClosed] = useState<string[]>([]);
  const [wrap, setWrap] = useState(() => localStorage.getItem("hearth2:run:wrap") === "1");
  const [follow, setFollow] = useState(true);
  const [clear, setClear] = useState<Record<string, number>>({});
  const [now, setNow] = useState(Date.now());
  const visible = runs.filter((r) => !closed.includes(r.id)).slice(-12);
  const current = visible.find((r) => r.id === active) ?? visible[visible.length - 1];
  useEffect(() => {
    if (current?.state.state !== "running") return;
    const i = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(i);
  }, [current?.state.state]);

  const items = visible.map((r) => ({
    id: r.id,
    label: r.task.project ? `${r.task.title} [${r.task.project}]` : r.task.title,
    icon: runIcon(r),
    closable: true,
  }));
  return (
    <ToolWindow
      id="run"
      title={t("Run")}
      tabs={visible.length ? { items, value: current?.id ?? null, onChange: (id) => set({ activeBuild: id }), onClose: (id) => setClosed((c) => [...c, id]) } : undefined}
    >
      {!current ? (
        <Empty title={t("Nothing is running")}>
          <span className="subtle">{t("Choose a task in the run widget in the toolbar, or press ⌃⌃ to Run Anything.")}</span>
        </Empty>
      ) : (
        <div className="row fill" style={{ alignItems: "stretch" }}>
          <div className="rail" role="toolbar" aria-orientation="vertical" aria-label={t("Run actions")}>
            <IconButton icon="rerun" title={t("Rerun")} shortcut="⌘R" size="small" onClick={() => rerun(current)} />
            <IconButton icon="stop" title={t("Stop")} shortcut="⌘F2" size="small" tone={current.state.state === "running" ? "danger" : undefined} disabled={current.state.state !== "running"} onClick={() => stop(current)} />
            <span className="rail-sep" />
            <IconButton icon="soft-wrap" title={t("Soft-Wrap")} size="small" pressed={wrap} onClick={() => { setWrap(!wrap); localStorage.setItem("hearth2:run:wrap", wrap ? "0" : "1"); }} />
            <IconButton icon="scroll-down" title={t("Scroll to the End")} size="small" pressed={follow} onClick={() => setFollow(!follow)} />
            <IconButton icon="delete" title={t("Clear All")} size="small" onClick={() => setClear((c) => ({ ...c, [current.id]: (c[current.id] ?? 0) + 1 }))} />
            {current.port && current.state.state === "running" && (
              <>
                <span className="rail-sep" />
                <IconButton icon="web" title={t("Open in Browser")} size="small" onClick={() => openUrl(`http://localhost:${current.port}`)} />
              </>
            )}
          </div>
          <div className="col fill">
            <div className="banner">
              <Icon name={runIcon(current)} />
              <span className="grow mono small">{current.command}</span>
              <span className="subtle">
                {current.state.state === "running" ? t("Running") : current.state.state === "succeeded" ? t("Finished") : current.state.state === "stopped" ? t("Stopped") : current.state.state === "failed" ? current.state.detail : ""}
                {" · "}{duration(current, now)}
              </span>
              <span className="chip" title={current.sandboxed ? t("Runs in the nono sandbox") : t("Runs without sandbox")}>
                <Icon name={current.sandboxed ? "locked" : "warning"} size={14} />
              </span>
            </div>
            {current.note && (
              <div className="banner warning">
                <Icon name="warning" />
                <span className="grow">{current.note}</span>
                <button className="link" onClick={() => set({ settingsOpen: "sandbox" })}>{t("Sandbox Settings…")}</button>
              </div>
            )}
            <Console runId={current.id} wrap={wrap} follow={follow} clearTick={clear[current.id] ?? 0} />
          </div>
        </div>
      )}
    </ToolWindow>
  );
}
