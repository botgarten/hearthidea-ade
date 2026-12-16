import { useEffect, useState } from "react";
import { api } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { attempt, showToolWindow } from "../../lib/actions";
import { Icon, IconButton, Empty, cx } from "../../ui";
import { Xterm } from "./Xterm";
import { ChatPanel } from "./ChatPanel";
import { dotClass, statusLabel, turnTime } from "./status";
import { t } from "../../lib/i18n";

export function AgentTab({ runId, active }: { runId: string; active: boolean }) {
  const run = useStore((s) => s.runs.find((r) => r.id === runId));
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (run?.status !== "running") return;
    const i = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(i);
  }, [run?.status]);
  if (!run) return <Empty title={t("This session was removed.")} />;
  return (
    <div className="editor-body">
      <div className="toolbar session-bar">
        <span className={`dot ${dotClass(run)}`} />
        <span className="session-status">{statusLabel(run.status)}</span>
        {turnTime(run, now) && <span className="subtle small">{turnTime(run, now)}</span>}
        <span className="subtle small ellipsis grow" title={run.detail ?? undefined}>{run.detail ?? ""}</span>
        <span className={cx("chip", !run.sandboxed && "warning")} title={run.sandboxed ? t("Runs in the nono sandbox") : t("Runs without sandbox")}>
          <Icon name={run.sandboxed ? "locked" : "warning"} size={14} />
          {run.sandboxed ? "Sandbox" : t("No sandbox")}
        </span>
        {run.chatCapable && (
          <IconButton icon={run.chat ? "terminal" : "agent-chat"} title={run.chat ? t("Show as Terminal") : t("Show as Chat (Experimental)")}
            onClick={() => attempt(() => api.agentSetChatMode(run.id, !run.chat), t("Can't switch the view"))} />
        )}
        {run.kind === "copilot" && <IconButton icon="settings" title={t("GitHub Copilot CLI Settings…")} onClick={() => set({ settingsOpen: "copilot" })} />}
        <IconButton icon="timeline" title={t("Journal")} onClick={() => showToolWindow("journal")} />
        {run.isRunning ? (
          <IconButton icon="stop" tone="danger" title={t("Stop Session")} onClick={() => api.agentStop(run.id)} />
        ) : (
          <IconButton icon="rerun" tone="success" title={t("Resume Session")} onClick={() => attempt(() => api.agentResume(run.id))} />
        )}
      </div>
      {run.error && <div className="banner error"><Icon name="error" /> <span className="grow">{run.error}</span></div>}
      {!run.isRunning && !run.error && (
        <div className="banner">
          <Icon name="info" />
          <span className="grow">{t("The session has ended.")}{run.exitCode != null ? ` (exit ${run.exitCode})` : ""}</span>
          <button className="link" onClick={() => attempt(() => api.agentResume(run.id))}>{t("Resume Session")}</button>
        </div>
      )}
      {run.chat ? <ChatPanel run={run} /> : <Xterm id={run.id} active={active} />}
    </div>
  );
}
