import { Suspense, lazy, useEffect, useState } from "react";
import { api } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { attempt, showStage, showToolWindow } from "../../lib/actions";
import { Icon, IconButton, Empty, agentIcon, cx } from "../../ui";
import { Xterm } from "./Xterm";
import { ChatPanel } from "./ChatPanel";
import { WorktreeBar } from "../vcs/worktrees";
import { dotClass, statusLabel, turnTime } from "./status";
import { t } from "../../lib/i18n";

const JournalView = lazy(() => import("../journal/JournalView"));

/**
 * An agent session: status bar, then its chat or terminal. In the Agents view the bar is the
 * heading of the stage ("full", with the journal as second page) or of the agent beside a spec ("dock").
 */
export function AgentTab({ runId, active, stage, journal = false }: { runId: string; active: boolean; stage?: "full" | "dock"; journal?: boolean }) {
  const run = useStore((s) => s.runs.find((r) => r.id === runId));
  const onRoot = useStore((s) => s.project?.root === run?.directory);
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (run?.status !== "running") return;
    const i = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(i);
  }, [run?.status]);
  if (!run) return <Empty title={t("This session was removed.")} />;
  return (
    <div className="editor-body">
      <div className={cx("toolbar session-bar", stage && `on-stage ${stage}`)}>
        {stage && <Icon name={agentIcon(run.kind)} size={stage === "full" ? 20 : 16} />}
        {stage && <span className="session-title ellipsis">{run.title || run.kindName}</span>}
        <span className={`dot ${dotClass(run)}`} />
        <span className="session-status">{statusLabel(run.status)}</span>
        {turnTime(run, now) && <span className="subtle small session-time">{turnTime(run, now)}</span>}
        <span className="subtle small ellipsis grow" title={run.detail ?? undefined}>{run.detail ?? ""}</span>
        <span className={cx("chip", !run.sandboxed && "warning")} title={run.sandboxed ? t("Runs in the nono sandbox") : t("Runs without sandbox")}>
          <Icon name={run.sandboxed ? "locked" : "warning"} size={14} />
          <span className="chip-text">{run.sandboxed ? "Sandbox" : t("No sandbox")}</span>
        </span>
        {run.chatCapable && (
          <IconButton icon={run.chat ? "terminal" : "agent-chat"} title={run.chat ? t("Show as Terminal") : t("Show as Chat (Experimental)")}
            onClick={() => attempt(() => api.agentSetChatMode(run.id, !run.chat), t("Can't switch the view"))} />
        )}
        {run.kind === "copilot" && <IconButton icon="settings" title={t("GitHub Copilot CLI Settings…")} onClick={() => set({ settingsOpen: "copilot" })} />}
        {run.kind !== "shell" && <IconButton icon="rollback" title={t("Checkpoints…")} onClick={() => set({ dialog: { kind: "checkpoints" } })} />}
        {stage === "full" ? (
          <div className="seg" role="radiogroup" aria-label={t("View")}>
            <button role="radio" aria-checked={!journal} className={cx(!journal && "on")} onClick={() => showStage({ view: "session" })}>{run.chat ? t("Chat") : t("Terminal")}</button>
            <button role="radio" aria-checked={journal} className={cx(journal && "on")} onClick={() => showStage({ view: "journal" })}>{t("Journal")}</button>
          </div>
        ) : (
          <IconButton icon="timeline" title={t("Journal")} onClick={() => showToolWindow("journal")} />
        )}
        {stage === "dock" && <IconButton icon="open-in-tool-window" title={t("Open Session")} onClick={() => showStage({ view: "session" })} />}
        {run.isRunning ? (
          <IconButton icon="stop" tone="danger" title={t("Stop Session")} onClick={() => api.agentStop(run.id)} />
        ) : (
          <IconButton icon="rerun" tone="success" title={t("Resume Session")} onClick={() => attempt(() => api.agentResume(run.id))} />
        )}
      </div>
      {onRoot && <WorktreeBar />}
      {run.error && <div className="banner error"><Icon name="error" /> <span className="grow">{run.error}</span></div>}
      {!run.isRunning && !run.error && (
        <div className="banner">
          <Icon name="info" />
          <span className="grow">{t("The session has ended.")}{run.exitCode != null ? ` (exit ${run.exitCode})` : ""}</span>
          <button className="link" onClick={() => attempt(() => api.agentResume(run.id))}>{t("Resume Session")}</button>
        </div>
      )}
      {journal && <Suspense fallback={<div className="empty" />}><JournalView /></Suspense>}
      <div className="col fill" style={{ display: journal ? "none" : "flex" }}>
        {run.chat ? <ChatPanel run={run} /> : <Xterm id={run.id} active={active} />}
      </div>
    </div>
  );
}
