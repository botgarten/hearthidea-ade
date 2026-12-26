import { useEffect, useRef, useState } from "react";
import { api, type AgentInfo, type AgentKind } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { startAgent, startAgentWith } from "../../lib/actions";
import { Button, Check, Icon, agentIcon, cx } from "../../ui";
import { branchFor, createWorktree } from "../vcs/worktrees";
import { useT } from "../../lib/i18n";

/** Start of a session on the stage: say what to do, pick the agent, go. */
export function LaunchPad() {
  const t = useT();
  const project = useStore((s) => s.project);
  const changes = useStore((s) => s.git?.changes.length ?? 0);
  const preferred = useStore((s) => s.prefs.defaultAgent as AgentKind);
  const [agents, setAgents] = useState<AgentInfo[]>([]);
  const [kind, setKind] = useState<AgentKind>(preferred);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const isRepo = useStore((s) => !!s.git?.isRepo);
  const [own, setOwn] = useState(false);
  const field = useRef<HTMLTextAreaElement>(null);
  useEffect(() => { api.agentKinds().then((a) => setAgents(a.filter((x) => x.installed && x.kind !== "shell"))).catch(() => {}); }, []);
  const chosen = agents.some((a) => a.kind === kind) ? kind : agents[0]?.kind;
  const go = async () => {
    if (busy || !chosen) return;
    setBusy(true);
    // On success the stage switches to the session; otherwise the text is still here.
    const dir = own && isRepo && project ? await createWorktree(project.root, branchFor(text)) : project?.root;
    if (dir) {
      if (text.trim()) await startAgentWith(chosen, text.trim(), dir);
      else await startAgent(chosen, undefined, dir);
    }
    setBusy(false);
  };
  const suggest = (s: string) => { setText(s); field.current?.focus(); };
  return (
    <div className="launch">
      <div className="launch-in">
        <span className="hearth" aria-hidden><i /></span>
        <h1>{t("What should the agent do in {project}?").replace("{project}", project?.name ?? "")}</h1>
        <div className="launch-box">
          <textarea ref={field} autoFocus rows={3} value={text} placeholder={t("Describe the task. The agent works in the nono sandbox and asks when it needs you.")}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); if (text.trim()) go(); } }} />
          <div className="launch-bar">
            <div className="launch-agents" role="radiogroup" aria-label={t("Agent")}>
              {agents.map((a) => (
                <button key={a.kind} role="radio" aria-checked={chosen === a.kind} className={cx("launch-agent", chosen === a.kind && "on")} title={a.displayName} onClick={() => setKind(a.kind)}>
                  <Icon name={agentIcon(a.kind)} size={16} /><span>{a.displayName}</span>
                </button>
              ))}
            </div>
            <Button variant="primary" disabled={busy || !chosen} onClick={go}>{busy ? t("Starting…") : t("Start")}</Button>
          </div>
        </div>
        {isRepo && (
          <div className="launch-own" title={t("The agent gets a copy of the project in a folder next to it, on its own branch. Uncommitted changes and ignored files (such as node_modules) are not in it.")}>
            <Check on={own} onChange={setOwn} label={t("Work in its own worktree")} />
          </div>
        )}
        <div className="launch-ideas">
          <button onClick={() => set({ dialog: { kind: "newSpec" } })}><Icon name="documentation" />{t("Start with a spec")}</button>
          {changes > 0 && <button onClick={() => suggest(t("Find likely bugs in the uncommitted changes."))}><Icon name="diff" />{t("Review uncommitted changes")}</button>}
          <button onClick={() => suggest(t("Explain the structure of this project."))}><Icon name="project" />{t("Explain this project")}</button>
          <button onClick={() => set({ dialog: { kind: "startAgent", data: chosen ? { kind: chosen } : undefined } })}><Icon name="settings" />{t("Model, resume, log in…")}</button>
        </div>
      </div>
    </div>
  );
}
