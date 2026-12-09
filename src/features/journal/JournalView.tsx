import { useEffect, useState } from "react";
import { api, type JournalNode } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { attempt, onJournal } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton, agentIcon, cx, useMenu } from "../../ui";
import { inputDialog } from "../../lib/prompt";
import { useT } from "../../lib/i18n";

const STATUS_ICON = { planned: "test-pending", running: "run-play", done: "test-passed", blocked: "test-failed", open: "help", answered: "green-check" } as const;

function NodeRow({ n, depth, current, onRevoke }: { n: JournalNode; depth: number; current?: string | null; onRevoke: (n: JournalNode) => void }) {
  const t = useT();
  const [open, setOpen] = useState(true);
  return (
    <>
      <div className={cx("journal-node", n.kind, n.revoked && "revoked", current === n.id && "current")} style={{ paddingLeft: 8 + depth * 16 }}>
        {n.children.length > 0 ? (
          <span onClick={() => setOpen(!open)} style={{ display: "inline-flex" }}><Icon name={open ? "chevron-down" : "chevron-right"} size={14} /></span>
        ) : <span style={{ width: 14, flex: "none" }} />}
        <Icon name={n.kind === "decision" ? "merge" : n.kind === "question" ? "help" : STATUS_ICON[n.status]} size={14} />
        <div className="col grow">
          <span className="jn-title">
            <span className="subtle mono small">{n.path}</span> {n.title}
            {!open && n.openBelow > 0 && <span className="chip small">{n.openBelow} {t("open")}</span>}
          </span>
          {n.why && <span className="small muted">{t("Why")}: {n.why}</span>}
          {n.rejected.length > 0 && <span className="small subtle">{t("Rejected")}: {n.rejected.join("; ")}</span>}
          {n.answer && <span className="small">→ {n.answer}</span>}
          {n.revoked && <span className="small c-warning">{t("Revoked")}: {n.revoked.reason}</span>}
        </div>
        {n.kind === "decision" && !n.revoked && <IconButton icon="revert" size="small" title={t("Revoke Decision…")} onClick={() => onRevoke(n)} />}
      </div>
      {open && n.children.map((c) => <NodeRow key={c.id} n={c} depth={depth + 1} current={current} onRevoke={onRevoke} />)}
    </>
  );
}

/** Journal tool window: the agent's plan, decisions and open questions (live). */
export default function JournalView() {
  const t = useT();
  const root = useStore((s) => s.project?.root);
  const runs = useStore((s) => s.runs.filter((r) => r.directory === s.project?.root && r.purpose === "session" && r.kind !== "shell"));
  const selectedRun = useStore((s) => s.selectedRun);
  const enabled = useStore((s) => s.prefs.journal);
  const run = runs.find((r) => r.id === selectedRun) ?? runs[0];
  const [data, setData] = useState<{ nodes: JournalNode[]; current?: string | null } | null>(null);
  const menu = useMenu();
  useEffect(() => {
    if (!run) return setData(null);
    const load = () => api.agentJournal(run.id).then(setData).catch(() => setData({ nodes: [] }));
    load();
    return onJournal((id) => id === run.id && load());
  }, [run?.id, root]);
  const revoke = async (n: JournalNode) => {
    if (!run) return;
    const reason = await inputDialog(t("Revoke Decision"), { label: `${n.title} — ${t("why is it wrong?")}`, ok: t("Revoke") });
    if (reason) attempt(() => api.agentRevoke(run.id, n.id, reason));
  };
  const roots = data?.nodes.filter((n) => !n.parent) ?? [];
  const pick = (e: React.MouseEvent) => menu(e, runs.map((r) => ({ label: r.title || r.kindName, icon: agentIcon(r.kind), run: () => set({ selectedRun: r.id }) })));
  return (
    <ToolWindow
      id="journal"
      title={t("Journal")}
      actions={runs.length > 1 ? <button className="chip button" onClick={pick}>{run?.title || run?.kindName} <Icon name="chevron-down" size={12} /></button> : undefined}
    >
      {!enabled ? (
        <Empty title={t("The journal is off")}><button className="btn" onClick={() => set({ settingsOpen: "agents" })}>{t("Settings…")}</button></Empty>
      ) : !run ? (
        <Empty title={t("No agent session")}><span className="subtle">{t("Agents record their plan, decisions and questions here.")}</span></Empty>
      ) : !roots.length ? (
        <Empty title={t("Nothing recorded yet")} />
      ) : (
        <div className="tree" style={{ paddingTop: 4 }}>
          {roots.map((n) => <NodeRow key={n.id} n={n} depth={0} current={data?.current} onRevoke={revoke} />)}
        </div>
      )}
    </ToolWindow>
  );
}
