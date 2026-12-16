import { useEffect, useState } from "react";
import { isShown, set, useStore } from "../../lib/store";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton, agentIcon } from "../../ui";
import { startAgent } from "../../lib/actions";
import { AgentTab } from "./AgentTab";
import { dotClass } from "./status";
import { useRunMenu } from "./AgentsView";
import { openSwitcher } from "./SessionSwitcher";
import { useT } from "../../lib/i18n";

/**
 * Agent Chat tool window (right by default): the sessions of this workspace as content tabs,
 * the selected one's terminal below. Sessions of other workspaces: ⌃⇥ (Session Switcher).
 */
export default function ChatView() {
  const t = useT();
  const root = useStore((s) => s.project?.root);
  const runs = useStore((s) => s.runs.filter((r) => r.directory === s.project?.root && r.purpose === "session"));
  const selected = useStore((s) => s.selectedRun);
  const current = runs.find((r) => r.id === selected) ?? runs.find((r) => r.isRunning) ?? runs[0];
  const open = useStore((s) => isShown(s.layout, "chat"));
  const runMenu = useRunMenu();
  const copilotChat = useStore((s) => s.prefs.copilotChat);
  // Keep visited sessions mounted so switching keeps the terminal state.
  const [mounted, setMounted] = useState<string[]>([]);
  useEffect(() => {
    if (current) setMounted((m) => (m.includes(current.id) ? m : [...m.filter((id) => runs.some((r) => r.id === id)), current.id]));
  }, [current?.id, root]);

  const items = runs.map((r) => ({
    id: r.id,
    label: (
      <span className="row" onContextMenu={(e) => runMenu(e, r)}>
        <span className={`dot ${dotClass(r)}`} />
        {r.title || r.kindName}
      </span>
    ),
    icon: agentIcon(r.kind),
  }));
  const actions = (
    <>
      <IconButton icon="add" title={t("New Agent Session…")} shortcut="⌃⇧A" onClick={() => set({ dialog: { kind: "startAgent" } })} />
      <IconButton icon="list-files" title={t("All Sessions…")} shortcut="⌃⇥" onClick={(e) => openSwitcher((e.currentTarget as HTMLElement).getBoundingClientRect())} />
    </>
  );
  return (
    <ToolWindow id="chat" title={t("Agent Chat")} actions={actions} tabs={runs.length ? { items, value: current?.id ?? null, onChange: (id) => set({ selectedRun: id }) } : undefined}>
      {!current ? (
        <Empty title={t("No agent session in this workspace")}>
          <span className="subtle">{t("Claude Code, Codex, Copilot, Gemini and OpenCode run in the nono sandbox.")}</span>
          <div className="row" style={{ marginTop: 10, gap: 8 }}>
            <button className="btn primary" onClick={() => startAgent("copilot")}>
              <Icon name="agent-copilot" size={16} />{copilotChat ? t("Start Copilot Chat") : t("Start GitHub Copilot")}
            </button>
            <button className="btn" onClick={() => set({ dialog: { kind: "startAgent" } })}>{t("New Agent Session…")}</button>
          </div>
        </Empty>
      ) : (
        mounted.filter((id) => runs.some((r) => r.id === id)).map((id) => (
          <div key={id} className="col fill" style={{ display: id === current.id ? "flex" : "none" }}>
            <AgentTab runId={id} active={open && id === current.id} />
          </div>
        ))
      )}
    </ToolWindow>
  );
}
