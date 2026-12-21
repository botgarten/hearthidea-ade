import { useState, type ReactNode } from "react";
import { marked } from "marked";
import DOMPurify from "dompurify";
import { api, type SpecPhase, type SpecView } from "../../lib/ipc";
import { useStore } from "../../lib/store";
import { attempt, openFile } from "../../lib/actions";
import { Button, Check, Empty, Icon, IconButton, cx } from "../../ui";
import { inputDialog } from "../../lib/prompt";
import { deleteSpec, putSpec, specStep, useSpecs } from "./specState";
import { useT } from "../../lib/i18n";
import { KissEditor } from "./KissEditor";
import { progressOf } from "./progress";
import { SpecTrack, TurnPill } from "./SpecTrack";

const PHASES: SpecPhase[] = ["requirements", "design", "tasks"];
const FILES: Record<SpecPhase, string> = { requirements: "requirements.md", design: "design.md", tasks: "tasks.md" };
const TITLE: Record<SpecPhase, string> = { requirements: "Requirements", design: "Design", tasks: "Tasks" };

export function Markdown({ text }: { text: string }) {
  return <div className="md-preview" dangerouslySetInnerHTML={{ __html: DOMPurify.sanitize(marked.parse(text, { async: false }) as string) }} />;
}

/**
 * A spec: phase stepper, document preview, checklist, findings, tasks with Run buttons. `stage`
 * (Agents view: its extra toolbar buttons) shows the steps as a track across the stage.
 */
export function SpecEditor({ specId, stage }: { specId: string; stage?: ReactNode }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const specs = useSpecs();
  const spec = specs?.find((s) => s.id === specId);
  const [phase, setPhase] = useState<SpecPhase | null>(null);
  if (!specs) return <div className="editor-body" />;
  if (!spec) return <Empty title={t("This spec no longer exists.")} />;
  if (spec.record.guided && spec.kiss) return <KissEditor spec={spec} stage={stage} />;
  return <FreeSpecEditor spec={spec} phase={phase} setPhase={setPhase} root={root} stage={stage} />;
}

/** The free flow (as in Kiro): requirements → design → tasks. */
function FreeSpecEditor({ spec, phase, setPhase, root, stage }: { stage?: ReactNode; spec: SpecView; phase: SpecPhase | null; setPhase: (p: SpecPhase) => void; root: string }) {
  const t = useT();
  const current = phase ?? spec.currentPhase ?? "tasks";
  const status = spec.status[current];
  const doc = spec.documents[current];
  const prevApproved = PHASES.indexOf(current) === 0 || spec.status[PHASES[PHASES.indexOf(current) - 1]] === "approved";
  const apply = (p: Promise<SpecView | undefined>) => p.then((s) => s && putSpec(s));
  const findings = spec.findings.filter((f) => f.phase === current);
  const checklist = spec.checklists[current] ?? [];
  const checks = spec.record.checks[current] ?? [];
  const progress = progressOf(spec);

  const generate = () => {
    if (current === "requirements") return specStep(spec.id, { action: "requirements", clarify: spec.record.guided });
    if (current === "design") return specStep(spec.id, { action: "design" });
    return specStep(spec.id, { action: "tasks" });
  };
  const revise = async () => {
    const feedback = await inputDialog(`${t("Revise")} ${t(TITLE[current])}`, { label: t("What should change?"), ok: t("Send to Agent") });
    if (feedback) specStep(spec.id, { action: "revise", phase: current, feedback });
  };

  return (
    <div className="editor-body">
      <div className="toolbar" style={{ borderBottom: "1px solid var(--border)", gap: 4 }}>
        <Icon name="documentation" />
        <span style={{ fontWeight: 600 }} className="ellipsis">{spec.name}</span>
        {!stage && <span className="sep" />}
        {!stage && <div className="steps" role="tablist">
          {PHASES.map((p, i) => (
            <button key={p} role="tab" aria-selected={current === p} className={cx("step", current === p && "current", spec.status[p])} onClick={() => setPhase(p)}>
              <span className="step-n">{spec.status[p] === "approved" ? <Icon name="green-check" size={12} /> : i + 1}</span>
              {t(TITLE[p])}
              {spec.status[p] === "changed" && <Icon name="warning" size={12} title={t("Changed after approval")} />}
            </button>
          ))}
        </div>}
        {stage && <TurnPill progress={progress} />}
        <span className="grow" />
        <Check on={spec.record.guided} label={t("Guided")} onChange={(v) => apply(attempt(() => api.specSetGuided(root, spec.id, v)))} />
        <IconButton icon="delete" title={t("Delete Spec…")} onClick={() => deleteSpec(spec)} />
        <IconButton icon="edit" title={t("Open in Editor")} disabled={!doc} onClick={() => openFile(`${spec.id}/${FILES[current]}`)} />
        {stage}
      </div>
      {/* Implementing happens on the tasks page, so both steps select it. */}
      {stage && <SpecTrack progress={progress} selected={current === "tasks" && status === "approved" ? "implement" : current} onPick={(id) => setPhase(id === "implement" ? "tasks" : id as SpecPhase)} />}
      <div className="row fill spec-main" style={{ alignItems: "stretch" }}>
        <div className="col fill">
          {!prevApproved && <div className="banner warning"><Icon name="warning" /><span className="grow">{t("Approve the previous phase first.")}</span></div>}
          {status === "changed" && <div className="banner warning"><Icon name="warning" /><span className="grow">{t("The document changed after approval. Review and approve it again.")}</span></div>}
          {doc ? <Markdown text={doc} /> : (
            <Empty title={`${t("No")} ${t(TITLE[current])} ${t("yet")}`}>
              <Button variant="primary" disabled={!prevApproved} onClick={generate} icon="ai">{t("Generate with Agent")}</Button>
            </Empty>
          )}
        </div>
        <aside className="spec-side">
          <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
            {status === "approved" ? (
              <Button small onClick={() => apply(attempt(() => api.specRevoke(root, spec.id, current)))}>{t("Revoke Approval")}</Button>
            ) : (
              <Button small variant="primary" disabled={!doc || !prevApproved} onClick={() => apply(attempt(() => api.specApprove(root, spec.id, current)))}>{t("Approve")}</Button>
            )}
            <Button small disabled={!doc} onClick={revise}>{t("Revise…")}</Button>
            <Button small disabled={!prevApproved} onClick={generate}>{doc ? t("Regenerate") : t("Generate")}</Button>
          </div>

          {findings.length > 0 && (
            <section>
              <h4>{t("Findings")}</h4>
              {findings.map((f) => (
                <div key={f.id} className={cx("finding", f.severity)}>
                  <Icon name={f.severity === "issue" ? "warning" : "info"} size={14} />
                  <span className="grow">{f.message}</span>
                  {f.answerQuestions ? (
                    <button className="link small" onClick={() => specStep(spec.id, { action: "answerQuestions" })}>{t("Answer")}</button>
                  ) : f.fix ? (
                    <button className="link small" onClick={() => specStep(spec.id, { action: "fix", finding: f.id, phase: f.phase })}>{t("Fix")}</button>
                  ) : null}
                </div>
              ))}
            </section>
          )}

          {checklist.length > 0 && (
            <section>
              <h4>{t("Review Checklist")}</h4>
              {checklist.map((c, i) => (
                <Check key={i} on={checks.includes(i)} label={c} onChange={(v) => apply(attempt(() => api.specSetChecks(root, spec.id, current, v ? [...checks, i] : checks.filter((x) => x !== i))))} />
              ))}
            </section>
          )}

          {current === "requirements" && spec.traces.length > 0 && (
            <section>
              <h4>{t("Traceability")}</h4>
              {spec.traces.map((tr) => (
                <div key={tr.criterion.id} className="row small" title={tr.criterion.text}>
                  <span className={`dot ${tr.state === "done" ? "done" : tr.state === "uncovered" ? "error" : "running"}`} style={{ animation: "none" }} />
                  <span className="mono">{tr.criterion.id}</span>
                  <span className="ellipsis subtle grow">{tr.criterion.text}</span>
                  {!tr.criterion.ears && <span className="chip warning" title={t("Not in EARS form")}>EARS</span>}
                </div>
              ))}
            </section>
          )}

          {current === "tasks" && spec.tasks.length > 0 && (
            <section>
              <div className="row">
                <h4 className="grow">{t("Tasks")} {spec.tasks.filter((x) => x.done).length}/{spec.tasks.length}</h4>
                <IconButton icon="run-all" size="small" tone="success" title={t("Run Remaining Tasks")} disabled={status !== "approved" || spec.complete} onClick={() => specStep(spec.id, { action: "runRemaining" })} />
                <IconButton icon="green-check" size="small" title={t("Verify Implementation")} onClick={() => specStep(spec.id, { action: "verify" })} />
              </div>
              {spec.tasks.map((task) => (
                <div key={task.id} className="row" style={{ paddingLeft: task.depth * 16, minHeight: 24 }}>
                  <Check on={task.done} onChange={(v) => apply(attempt(() => api.specSetTask(root, spec.id, task.line, v)))} />
                  <span className={cx("grow small", task.done && "subtle")} title={[...task.details, task.requirements.length ? `Requirements: ${task.requirements.join(", ")}` : ""].join("\n")}>
                    {task.id} {task.title}
                  </span>
                  {!task.done && status === "approved" && (
                    <IconButton icon="run-play" size="small" tone="success" title={t("Start Task")} onClick={() => specStep(spec.id, { action: "run", task: task.id })} />
                  )}
                </div>
              ))}
            </section>
          )}

          <section className="spec-idea">
            <h4>{t("Idea")}</h4>
            <div className="small muted selectable" style={{ whiteSpace: "pre-wrap" }}>{spec.record.idea}</div>
          </section>
        </aside>
      </div>
    </div>
  );
}
