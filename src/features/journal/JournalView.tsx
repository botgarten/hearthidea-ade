import { useEffect, useMemo, useState } from "react";
import { api, type JournalNode, type RunView } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { attempt, onJournal } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Button, Empty, Icon, IconButton, agentIcon, cx, useMenu, type IconName } from "../../ui";
import { useT } from "../../lib/i18n";

type Filter = "all" | "steps" | "decisions" | "open";
const FILTERS: { id: Filter; label: string }[] = [
  { id: "all", label: "All" },
  { id: "steps", label: "Steps" },
  { id: "decisions", label: "Decisions" },
  { id: "open", label: "Still open" },
];

/** Icon and tone of an entry (tones map to CSS colours: accent, success, warning, decision, answer, muted). */
function look(n: JournalNode): { icon: IconName; tone: string } {
  if (n.revoked) return { icon: "undo", tone: "decision" };
  if (n.kind === "decision") return { icon: "local-branch", tone: "decision" };
  if (n.kind === "question") return n.status === "answered" ? { icon: "info", tone: "answer" } : { icon: "help", tone: "warning" };
  switch (n.status) {
    case "running": return { icon: "run-play", tone: "accent" };
    case "done": return { icon: "checkmark", tone: "success" };
    case "blocked": return { icon: "warning", tone: "warning" };
    default: return { icon: "test-pending", tone: "muted" };
  }
}

/** Short status word next to the title, like Hearth IDE. */
function statusLabel(n: JournalNode): { text: string; tone: string } | null {
  if (n.revoked) return { text: "revoked", tone: "decision" };
  if (n.kind === "step" && n.status === "running") return { text: "in progress", tone: "accent" };
  if (n.kind === "step" && n.status === "done") return { text: "done", tone: "success" };
  if (n.kind === "step" && n.status === "blocked") return { text: "blocked", tone: "warning" };
  if (n.kind === "question" && n.status === "open") return { text: "open", tone: "warning" };
  if (n.kind === "question" && n.status === "answered") return { text: "answered", tone: "success" };
  return null;
}

const isOpen = (n: JournalNode) => !n.revoked && (n.status === "open" || n.status === "blocked" || n.status === "running");

function matches(n: JournalNode, f: Filter): boolean {
  const own = f === "all" || (f === "steps" && n.kind === "step") || (f === "decisions" && n.kind === "decision") || (f === "open" && isOpen(n));
  return own || n.children.some((c) => matches(c, f));
}

function flatten(nodes: JournalNode[], out: Map<string, JournalNode> = new Map()) {
  for (const n of nodes) {
    out.set(n.id, n);
    flatten(n.children, out);
  }
  return out;
}

interface Row { node: JournalNode; depth: number }

/** Detail card under an entry: reasoning, rejected alternatives, answer, revocation. */
function DetailCard({ n, depth, byId, run }: { n: JournalNode; depth: number; byId: Map<string, JournalNode>; run: RunView }) {
  const t = useT();
  const [revoking, setRevoking] = useState(false);
  const [reason, setReason] = useState("");
  const kind = n.kind === "step" ? t("Step") : n.kind === "decision" ? t("Decision") : t("Question");
  const revoke = async () => {
    await attempt(() => api.agentRevoke(run.id, n.id, reason.trim()), t("Can't revoke the entry"));
    setRevoking(false);
    setReason("");
  };
  const replacement = n.revoked?.replacedBy ? byId.get(n.revoked.replacedBy) : undefined;
  return (
    <div className="jn-card" style={{ marginLeft: 30 + depth * 18 }}>
      <div className="jn-card-title">{kind} · <span className="mono">{n.path}</span></div>
      <div className="jn-field-text selectable">{n.title}</div>
      {n.why && <Field label={t("Reasoning")}>{n.why}</Field>}
      {n.rejected.length > 0 && (
        <Field label={t("Rejected alternatives")}>
          <ul className="jn-list">{n.rejected.map((r, i) => <li key={i}>{r}</li>)}</ul>
        </Field>
      )}
      {n.answer && <Field label={t("Answer")}>{n.answer}</Field>}
      {n.revoked ? (
        <div className="jn-revoked">
          <div className="jn-card-title"><Icon name="undo" size={14} /> {t("Revoked")}</div>
          {n.revoked.reason && <div className="selectable">{n.revoked.reason}</div>}
          {replacement && <div className="small subtle">{t("Replaced by")} {replacement.title}</div>}
        </div>
      ) : revoking ? (
        <div className="jn-revoke-form">
          <textarea className="field" rows={2} autoFocus value={reason} placeholder={t("Why? (optional)")} onChange={(e) => setReason(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) revoke(); if (e.key === "Escape") setRevoking(false); }} />
          <div className="row">
            <Button small variant="primary" disabled={!run.isRunning} title={run.isRunning ? undefined : t("The session is not running.")} onClick={revoke}>{t("Revoke and tell the agent")}</Button>
            <Button small onClick={() => setRevoking(false)}>{t("Cancel")}</Button>
          </div>
        </div>
      ) : (
        <div className="row"><Button small icon="undo" onClick={() => setRevoking(true)}>{t("Revoke…")}</Button></div>
      )}
    </div>
  );
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="jn-field">
      <div className="jn-field-label">{label}</div>
      <div className="jn-field-text selectable">{children}</div>
    </div>
  );
}

/** Journal tool window: the agent's steps, decisions and questions as a tree – the overview to read
 *  instead of the agent's whole output (like Hearth IDE). Entries can be revoked. */
export default function JournalView() {
  const t = useT();
  const root = useStore((s) => s.project?.root);
  const runs = useStore((s) => s.runs.filter((r) => r.directory === s.project?.root && r.purpose === "session" && r.kind !== "shell"));
  const selectedRun = useStore((s) => s.selectedRun);
  const enabled = useStore((s) => s.prefs.journal);
  const run = runs.find((r) => r.id === selectedRun) ?? runs[0];
  const [data, setData] = useState<{ nodes: JournalNode[]; current?: string | null } | null>(null);
  const [filter, setFilter] = useState<Filter>("all");
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [details, setDetails] = useState<Set<string>>(new Set());
  const menu = useMenu();
  useEffect(() => {
    if (!run) return setData(null);
    const load = () => api.agentJournal(run.id).then(setData).catch(() => setData({ nodes: [] }));
    load();
    return onJournal((id) => id === run.id && load());
  }, [run?.id, root]);

  const nodes = data?.nodes ?? [];
  const byId = useMemo(() => flatten(nodes), [nodes]);
  const rows = useMemo(() => {
    const out: Row[] = [];
    const visit = (list: JournalNode[], depth: number) => {
      for (const n of list) {
        if (!matches(n, filter)) continue;
        out.push({ node: n, depth });
        if (!collapsed.has(n.id)) visit(n.children, depth + 1);
      }
    };
    visit(nodes, 0);
    return out;
  }, [nodes, filter, collapsed]);
  const parents = useMemo(() => [...byId.values()].filter((n) => n.children.length).map((n) => n.id), [byId]);
  const toggle = (set: Set<string>, id: string) => {
    const x = new Set(set);
    if (!x.delete(id)) x.add(id);
    return x;
  };
  const askToRecord = async () => {
    if (!run) return;
    const text = await attempt(() => api.journalInstruction());
    if (text) attempt(() => api.agentSendPrompt(run.id, text), t("Can't send the prompt"));
  };

  const pick = (e: React.MouseEvent) => menu(e, runs.map((r) => ({ label: r.title || r.kindName, icon: agentIcon(r.kind), run: () => set({ selectedRun: r.id }) })));
  const actions = (
    <>
      {runs.length > 1 && <button className="chip button" onClick={pick}><Icon name={agentIcon(run!.kind)} size={14} />{run?.title || run?.kindName} <Icon name="chevron-down" size={12} /></button>}
      {nodes.length > 0 && (
        <IconButton icon={collapsed.size ? "expand-all" : "collapse-all"} title={collapsed.size ? t("Expand All") : t("Collapse All")}
          onClick={() => setCollapsed(collapsed.size ? new Set() : new Set(parents))} />
      )}
    </>
  );

  return (
    <ToolWindow id="journal" title={t("Journal")} actions={actions}>
      {!enabled ? (
        <Empty title={t("The journal is off")}>
          <span className="subtle">{t("Agents started while it is off do not get the journal command.")}</span>
          <button className="btn" style={{ marginTop: 8 }} onClick={() => set({ settingsOpen: "agents" })}>{t("Settings…")}</button>
        </Empty>
      ) : !run ? (
        <Empty title={t("No agent session")}><span className="subtle">{t("Agents record their plan, decisions and questions here.")}</span></Empty>
      ) : !nodes.length ? (
        <Empty title={t("No history yet")}>
          <span className="subtle">{t("Steps and decisions the agent records with hearth-journal appear here as a tree.")}</span>
          {run.isRunning && <button className="btn primary" style={{ marginTop: 8 }} onClick={askToRecord}>{t("Ask the agent to record its work")}</button>}
        </Empty>
      ) : (
        <div className="col fill">
          <div className="jn-filter" role="radiogroup" aria-label={t("Filter")}>
            {FILTERS.map((f) => (
              <button key={f.id} role="radio" aria-checked={filter === f.id} className={cx("chip button", filter === f.id && "selected")} onClick={() => setFilter(f.id)}>{t(f.label)}</button>
            ))}
          </div>
          <div className="jn-tree" role="tree">
            {!rows.length && <div className="le-empty">{t("Nothing matches the filter.")}</div>}
            {rows.map(({ node: n, depth }) => {
              const l = look(n);
              const st = statusLabel(n);
              const isCurrent = data?.current === n.id;
              const shown = details.has(n.id);
              return (
                <div key={n.id} role="treeitem" aria-expanded={n.children.length ? !collapsed.has(n.id) : undefined}>
                  <div className={cx("jn-row", `jn-${n.kind}`, n.revoked && "jn-revoked-row", isCurrent && "jn-current-row", shown && "selected", n.kind === "step" && n.status === "running" && "jn-running")}
                    style={{ paddingLeft: 6 + depth * 18 }} onClick={() => setDetails((d) => toggle(d, n.id))}>
                    {n.children.length ? (
                      <button className="jn-twisty" aria-label={collapsed.has(n.id) ? t("Expand") : t("Collapse")}
                        onClick={(e) => { e.stopPropagation(); setCollapsed((c) => toggle(c, n.id)); }}>
                        <Icon name={collapsed.has(n.id) ? "chevron-right" : "chevron-down"} size={14} />
                      </button>
                    ) : <span className="jn-twisty" />}
                    <span className={cx("jn-icon", `tone-${l.tone}`)}><Icon name={l.icon} size={14} /></span>
                    <span className="jn-title"><span className="jn-title-text" title={n.title}>{n.title}</span></span>
                    <span className="jn-meta">
                      {st && <span className={cx("jn-status", `tone-${st.tone}`)}>{t(st.text)}</span>}
                      {isCurrent && <span className="jn-current">{t("current")}</span>}
                      {collapsed.has(n.id) && n.openBelow > 0 && <span className="jn-status tone-warning">{n.openBelow} {t("open")}</span>}
                      <Icon name="info" size={14} className="jn-info" />
                    </span>
                  </div>
                  {shown && <DetailCard n={n} depth={depth} byId={byId} run={run} />}
                </div>
              );
            })}
          </div>
        </div>
      )}
    </ToolWindow>
  );
}
