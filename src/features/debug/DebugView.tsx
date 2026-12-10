import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useStore } from "../../lib/store";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Button, Empty, Icon, IconButton, Split, cx } from "../../ui";
import { t as tr, useT } from "../../lib/i18n";
import { inputDialog } from "../../lib/prompt";
import { useBuildProjects } from "../run/buildState";
import { BreakpointsPanel } from "./BreakpointsPanel";
import {
  attachToPort, clearSession, control, debugTask, evaluate, loadBreakpoints, removeAllBreakpoints, scopes, selectFrame, selectThread, stopDebugging,
  toggleMuted, useDebug, variables, type DapFrame, type DapScope, type DapVariable,
} from "./debugState";

export async function askAttach() {
  const v = await inputDialog(tr("Attach to Process"), { label: tr("Debug port of a JVM started with -agentlib:jdwp=transport=dt_socket,server=y,address=5005"), value: "5005", ok: tr("Attach") });
  const port = Number(v);
  if (v && Number.isInteger(port) && port > 0 && port < 65536) attachToPort(port);
}

/** Debug tool window: controls, threads and frames, variables, console with evaluation. */
export default function DebugView() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  useEffect(() => loadBreakpoints(root), [root]);
  const session = useDebug((s) => s.session);
  const muted = useDebug((s) => s.muted);
  const count = useDebug((s) => Object.values(s.breakpoints).reduce((n, l) => n + l.length, 0));
  const [tab, setTab] = useState<"debugger" | "breakpoints">("debugger");
  // A new session (or a pause) brings the debugger back to the front.
  const sessionKey = session ? `${session.title}:${session.status === "suspended"}` : "";
  useEffect(() => { if (sessionKey) setTab("debugger"); }, [sessionKey]);
  const suspended = session?.status === "suspended";
  const live = !!session && session.status !== "ended";

  const actions = (
    <>
      <IconButton icon="mute-breakpoints" title={muted ? t("Unmute Breakpoints") : t("Mute Breakpoints")} pressed={muted} onClick={toggleMuted} />
      <IconButton icon="attach-process" title={t("Attach to Process…")} onClick={askAttach} />
    </>
  );

  return (
    <ToolWindow id="debug" title={session ? `${t("Debug")}: ${session.title}` : t("Debug")} actions={actions}
      tabs={{ items: [{ id: "debugger", label: t("Debugger"), icon: "debug" }, { id: "breakpoints", label: count ? `${t("Breakpoints")} (${count})` : t("Breakpoints"), icon: "breakpoint" }], value: tab, onChange: setTab }}>
      {tab === "breakpoints" ? (
        <BreakpointsPanel />
      ) : !session ? (
        <NoSession count={count} />
      ) : (
        <div className="col fill">
          <div className="toolbar" role="toolbar" aria-label={t("Debugger actions")} style={{ borderBottom: "1px solid var(--border)" }}>
            <IconButton icon="resume" size="small" tone="success" title={t("Resume Program")} shortcut="F9" disabled={!suspended} onClick={() => control("continue")} />
            <IconButton icon="pause" size="small" title={t("Pause Program")} disabled={session.status !== "running"} onClick={() => control("pause")} />
            <IconButton icon="stop" size="small" tone="danger" title={t("Stop")} shortcut="⌘F2" disabled={!live} onClick={stopDebugging} />
            <span className="sep" />
            <IconButton icon="step-over" size="small" title={t("Step Over")} shortcut="F8" disabled={!suspended} onClick={() => control("next")} />
            <IconButton icon="step-into" size="small" title={t("Step Into")} shortcut="F7" disabled={!suspended} onClick={() => control("stepIn")} />
            <IconButton icon="step-out" size="small" title={t("Step Out")} shortcut="⇧F8" disabled={!suspended} onClick={() => control("stepOut")} />
            <span className="sep" />
            <span className={cx("chip", suspended ? "warning" : session.status === "running" ? "success" : undefined)}>
              {session.status === "attaching" ? t("Attaching…") : session.status === "running" ? t("Running") : session.status === "suspended" ? `${t("Paused")}${session.reason ? ` (${t(session.reason)})` : ""}` : t("Ended")}
            </span>
            <span className="grow" />
            {session.status === "ended" && <IconButton icon="close" size="small" title={t("Close Session")} onClick={clearSession} />}
          </div>
          <Split dir="h" initial={300} min={160} storageKey="debug-frames">
            <Frames />
            <Split dir="v" initial={220} min={80} storageKey="debug-vars">
              <Variables />
              <Console />
            </Split>
          </Split>
        </div>
      )}
    </ToolWindow>
  );
}

function NoSession({ count }: { count: number }) {
  const t = useT();
  const { projects } = useBuildProjects();
  const tasks = projects.flatMap((p) => p.tasks).filter((x) => x.debuggable);
  return (
    <Empty title={t("No debug session")}>
      <span className="subtle" style={{ maxWidth: 460, textAlign: "center" }}>
        {t("Click left of a line number in a Java file to set a breakpoint, then start a Spring Boot app or tests with Debug.")}
      </span>
      {tasks.length > 0 && (
        <div className="row" style={{ flexWrap: "wrap", justifyContent: "center", gap: 6, marginTop: 6 }}>
          {tasks.slice(0, 6).map((task) => (
            <Button key={task.id} icon="debug" onClick={() => debugTask(task)}>{task.title}{task.project ? ` [${task.project}]` : ""}</Button>
          ))}
        </div>
      )}
      <div className="row" style={{ gap: 6, marginTop: 6 }}>
        <Button icon="attach-process" onClick={askAttach}>{t("Attach to Process…")}</Button>
        {count > 0 && <Button onClick={removeAllBreakpoints}>{t("Remove All Breakpoints")} ({count})</Button>}
      </div>
    </Empty>
  );
}

function Frames() {
  const t = useT();
  const session = useDebug((s) => s.session)!;
  const root = useStore((s) => s.project?.root ?? "");
  const local = (f: DapFrame) => !!f.source?.path?.startsWith(root + "/");
  return (
    <div className="col fill">
      {session.threads.length > 0 && (
        <div className="toolbar">
          <select className="select" style={{ width: "100%" }} value={session.threadId ?? ""} onChange={(e) => selectThread(Number(e.target.value))} aria-label={t("Thread")}>
            {session.threads.map((th) => <option key={th.id} value={th.id}>{th.name}</option>)}
          </select>
        </div>
      )}
      <div className="tree fill debug-frames" role="list">
        {session.status !== "suspended" ? (
          <div className="subtle small" style={{ padding: "8px 12px" }}>{session.status === "running" ? t("Frames are shown while the program is paused.") : ""}</div>
        ) : session.frames.map((f) => (
          <div key={f.id} role="listitem" className={cx("tree-row", session.frameId === f.id && "selected", !local(f) && "lib")} style={{ paddingLeft: 8 }}
            onClick={() => selectFrame(f)} title={f.source?.path ?? f.source?.name}>
            <Icon name={local(f) ? "current-frame" : "node-field"} size={14} />
            <span className="ellipsis">{f.name}</span>
            <span className="subtle small">{f.source?.name}:{f.line}</span>
          </div>
        ))}
      </div>
    </div>
  );
}

function Variables() {
  const t = useT();
  const frameId = useDebug((s) => (s.session?.status === "suspended" ? s.session.frameId : undefined));
  const [list, setList] = useState<DapScope[] | null>(null);
  useEffect(() => {
    setList(null);
    if (frameId == null) return;
    let alive = true;
    scopes(frameId).then((s) => alive && setList(s), () => alive && setList([]));
    return () => { alive = false; };
  }, [frameId]);
  if (frameId == null) return <Empty title={t("Variables")}><span className="subtle small">{t("Shown while the program is paused.")}</span></Empty>;
  return (
    <div className="tree fill" role="tree" aria-label={t("Variables")}>
      {list?.map((s, i) => <VarNode key={`${frameId}-${s.name}`} depth={0} v={{ name: s.name, value: "", variablesReference: s.variablesReference }} open={i === 0 && !s.expensive} scope />)}
    </div>
  );
}

function VarNode({ v, depth, open: initial = false, scope }: { v: DapVariable; depth: number; open?: boolean; scope?: boolean }) {
  const [open, setOpen] = useState(initial);
  const [kids, setKids] = useState<DapVariable[] | null>(null);
  const expandable = v.variablesReference > 0;
  useEffect(() => {
    if (open && expandable && !kids) variables(v.variablesReference).then(setKids, () => setKids([]));
  }, [open, expandable, kids, v.variablesReference]);
  return (
    <>
      <div className="tree-row debug-var" role="treeitem" aria-expanded={expandable ? open : undefined} style={{ paddingLeft: 6 + depth * 16 }}
        onClick={() => expandable && setOpen(!open)} title={v.value}>
        <span style={{ width: 14, display: "inline-flex", visibility: expandable ? "visible" : "hidden" }}><Icon name={open ? "chevron-down" : "chevron-right"} size={14} /></span>
        {!scope && <Icon name={depth === 0 ? "node-variable" : "node-field"} size={14} />}
        <span className={scope ? undefined : "v-name"} style={scope ? { fontWeight: 600 } : undefined}>{v.name}</span>
        {!scope && <><span className="subtle">=</span><span className="v-value ellipsis selectable">{v.value}</span></>}
        {v.type && <span className="v-type small ellipsis">{v.type.split(".").pop()}</span>}
      </div>
      {open && kids?.slice(0, 500).map((k, i) => <VarNode key={`${k.name}-${i}`} v={k} depth={depth + 1} />)}
    </>
  );
}

const NO_LINES: never[] = [];

function Console() {
  const t = useT();
  const lines = useDebug((s) => s.session?.console ?? NO_LINES);
  const canEval = useDebug((s) => s.session?.status === "suspended");
  const [expr, setExpr] = useState("");
  const [history, setHistory] = useState<string[]>([]);
  const [hi, setHi] = useState(-1);
  const ref = useRef<HTMLPreElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [lines]);
  const run = () => {
    if (!expr.trim()) return;
    evaluate(expr);
    setHistory((h) => [...h.filter((x) => x !== expr), expr].slice(-50));
    setHi(-1);
    setExpr("");
  };
  return (
    <div className="col fill">
      <pre ref={ref} className="debug-console" role="log">
        {lines.map((l, i) => <div key={i} className={l.kind}>{l.text}</div>)}
      </pre>
      <div className="debug-eval">
        <Icon name="evaluate" />
        <input className="field mono grow" value={expr} disabled={!canEval} placeholder={canEval ? t("Evaluate expression (Enter), e.g. order.getTotal()") : t("Pause the program to evaluate expressions")}
          onChange={(e) => setExpr(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") run();
            else if (e.key === "ArrowUp" && history.length) { e.preventDefault(); const n = hi < 0 ? history.length - 1 : Math.max(0, hi - 1); setHi(n); setExpr(history[n]); }
            else if (e.key === "ArrowDown" && hi >= 0) { e.preventDefault(); const n = hi + 1; if (n >= history.length) { setHi(-1); setExpr(""); } else { setHi(n); setExpr(history[n]); } }
          }} />
      </div>
    </div>
  );
}
