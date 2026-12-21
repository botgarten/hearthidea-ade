import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { set, useStore } from "../../lib/store";
import { showStage } from "../../lib/actions";
import { IconButton, cx } from "../../ui";
import { useT } from "../../lib/i18n";
import { AgentTab } from "../agents/AgentTab";
import { SpecEditor } from "../specs/SpecEditor";
import { LaunchPad } from "./LaunchPad";
import { SpecBoard } from "./SpecBoard";

const DOCK_KEY = "hearth2:stageDock";

/**
 * Centre of the Agents view: the selected session (chat or terminal, and its journal), a spec with
 * the agent working next to it, all specs, or the start of a new one.
 */
export function Stage() {
  const t = useT();
  const stage = useStore((s) => s.stage);
  const runs = useStore((s) => s.runs.filter((r) => r.directory === s.project?.root && r.purpose === "session"));
  const selected = useStore((s) => s.selectedRun);
  const current = runs.find((r) => r.id === selected) ?? runs.find((r) => r.isRunning) ?? runs[0];
  // Visited sessions stay mounted, so switching keeps the terminal state.
  const [mounted, setMounted] = useState<string[]>([]);
  useEffect(() => {
    if (current) setMounted((m) => (m.includes(current.id) ? m : [...m.filter((id) => runs.some((r) => r.id === id)), current.id]));
  }, [current?.id]);

  // Spec and agent sit side by side when there is room, else one above the other.
  const box = useRef<HTMLDivElement>(null);
  const [wide, setWide] = useState(false);
  useLayoutEffect(() => {
    const ro = new ResizeObserver(([e]) => setWide(e.contentRect.width >= 1040));
    ro.observe(box.current!);
    return () => ro.disconnect();
  }, []);
  const [share, setShare] = useState(() => Number(localStorage.getItem(DOCK_KEY)) || 0.4);
  const drag = (e: React.MouseEvent) => {
    e.preventDefault();
    const r = box.current!.getBoundingClientRect();
    const move = (ev: MouseEvent) => {
      const v = wide ? (r.right - ev.clientX) / r.width : (r.bottom - ev.clientY) / r.height;
      setShare(Math.max(0.2, Math.min(0.7, v)));
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      document.body.style.cursor = "";
      setShare((v) => { localStorage.setItem(DOCK_KEY, String(v)); return v; });
    };
    document.body.style.cursor = wide ? "col-resize" : "row-resize";
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };

  const onSession = stage.view === "session" || stage.view === "journal";
  const spec = stage.view === "spec" ? stage.spec : null;
  const docked = !!spec && stage.dock;
  const showAgent = (onSession && !!current) || docked;
  return (
    <div ref={box} className={cx("stage", wide && "wide")}>
      {stage.view === "spec" && !spec && <SpecBoard />}
      {(stage.view === "new" || (onSession && !current)) && <LaunchPad />}
      {spec && (
        <div className="stage-spec">
          <SpecEditor key={spec} specId={spec} stage={(
            <IconButton icon="agent-chat" title={stage.dock ? t("Hide Agent") : t("Show Agent")} pressed={stage.dock} onClick={() => set({ stage: { ...stage, dock: !stage.dock } })} />
          )} />
        </div>
      )}
      {docked && <div className="stage-split" role="separator" aria-orientation={wide ? "vertical" : "horizontal"} onMouseDown={drag} />}
      <div className="stage-agent" style={{ display: showAgent ? "flex" : "none", flex: docked ? `0 0 ${share * 100}%` : 1 }}>
        {mounted.filter((id) => runs.some((r) => r.id === id)).map((id) => (
          <div key={id} className="col fill" style={{ display: id === current?.id ? "flex" : "none" }}>
            <AgentTab runId={id} active={id === current?.id && stage.view === "session"} stage={docked ? "dock" : "full"} journal={id === current?.id && stage.view === "journal"} />
          </div>
        ))}
        {!current && docked && (
          <div className="empty">
            <div className="empty-title">{t("No agent is working on this spec yet")}</div>
            <span className="subtle">{t("The next step starts one with your default agent.")}</span>
            <button className="btn secondary" onClick={() => showStage({ view: "new" })}>{t("New Session")}</button>
          </div>
        )}
      </div>
    </div>
  );
}
