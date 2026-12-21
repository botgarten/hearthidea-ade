import { useEffect, useState, type ReactNode } from "react";
import { api, type AgentInfo, type AgentKind, type KissStep, type ReviewKind, type SpecReview, type SpecView, type StepState } from "../../lib/ipc";
import { get, useStore } from "../../lib/store";
import { attempt, notify, openFile, refreshGit } from "../../lib/actions";
import { Button, Check, Empty, Icon, IconButton, cx } from "../../ui";
import { inputDialog } from "../../lib/prompt";
import { deleteSpec, putSpec, specStep } from "./specState";
import { Markdown } from "./SpecEditor";
import { KISS_TITLES, progressOf } from "./progress";
import { SpecTrack, TurnPill } from "./SpecTrack";
import { useT } from "../../lib/i18n";

/** KissSDD steps: title, who does the work, and what it produces. */
export const STEPS: { step: KissStep; title: string; who: "both" | "ai"; about: string }[] = [
  { step: "functional", title: KISS_TITLES.functional, who: "both", about: "User stories and acceptance criteria: business processes and rules." },
  { step: "technical", title: KISS_TITLES.technical, who: "both", about: "Project-wide: languages, frameworks, architecture, build and test commands. Shared by all specs." },
  { step: "plan", title: KISS_TITLES.plan, who: "ai", about: "A concrete implementation plan from the user stories and the technical spec." },
  { step: "review", title: KISS_TITLES.review, who: "both", about: "An agent reviews the plan, you approve it." },
  { step: "implement", title: KISS_TITLES.implement, who: "ai", about: "The agent implements the tasks, writes the tests and runs them." },
  { step: "final", title: KISS_TITLES.final, who: "both", about: "An agent reviews the implementation, you give the final approval." },
  { step: "complete", title: KISS_TITLES.complete, who: "both", about: "Commit, push and close the issue. Then the next iteration starts at step 1." },
];
export const stepTitle = (s?: KissStep | null) => STEPS.find((x) => x.step === s)?.title ?? "Complete";

const SESSION = "";

function StepDot({ n, state }: { n: number; state: StepState }) {
  return <span className="step-n">{state === "done" ? <Icon name="green-check" size={12} /> : n}</span>;
}

/** A spec in guided mode: the seven KissSDD steps. `stage`: see SpecEditor. */
export function KissEditor({ spec, stage }: { spec: SpecView; stage?: ReactNode }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const kiss = spec.kiss!;
  const [picked, setPicked] = useState<KissStep | null>(null);
  const [reviewer, setReviewer] = useState<AgentKind | "">(SESSION);
  const [agents, setAgents] = useState<AgentInfo[]>([]);
  useEffect(() => { api.agentKinds().then((a) => setAgents(a.filter((x) => x.installed && x.kind !== "shell"))).catch(() => {}); }, []);

  const step = picked ?? kiss.current ?? "complete";
  const state = (s: KissStep) => kiss.steps.find((x) => x.step === s)!.state;
  const st = state(step);
  const info = STEPS.find((x) => x.step === step)!;
  const apply = (p: Promise<SpecView | undefined>) => p.then((s) => s && putSpec(s));
  const approve = (s: KissStep) => apply(attempt(() => api.specStepApprove(root, spec.id, s)));
  const revoke = (s: KissStep) => apply(attempt(() => api.specStepRevoke(root, spec.id, s)));
  const blocked = st === "blocked";
  const progress = progressOf(spec);

  const reviseDoc = async (title: string, send: (feedback: string) => void) => {
    const feedback = await inputDialog(`${t("Revise")} ${t(title)}`, { label: t("What should change?"), ok: t("Send to Agent") });
    if (feedback) send(feedback);
  };
  const review = (kind: ReviewKind) => specStep(spec.id, { action: "review", kind }, reviewer || undefined);

  const approval = (s: KissStep, label: string) => {
    const v = state(s);
    if (v === "done") return <Button small onClick={() => revoke(s)}>{t("Revoke Approval")}</Button>;
    return <Button small variant="primary" disabled={v === "blocked" || v === "todo"} onClick={() => approve(s)}>{t(label)}</Button>;
  };

  const reviewerPicker = (
    <label className="row small" style={{ gap: 6 }}>
      <span className="subtle">{t("Reviewer")}</span>
      <select className="select" value={reviewer} onChange={(e) => setReviewer(e.target.value as AgentKind | "")}>
        <option value={SESSION}>{t("Session agent")}</option>
        {agents.map((a) => <option key={a.kind} value={a.kind}>{a.displayName}</option>)}
      </select>
    </label>
  );

  const reviewPanel = (kind: ReviewKind, r: SpecReview | null | undefined) => (
    <section>
      <h4>{t("Agent Review")}</h4>
      {reviewerPicker}
      <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
        <Button small icon="ai" disabled={blocked} onClick={() => review(kind)}>{r ? t("Review Again") : t("Review with Agent")}</Button>
        {r?.verdict === "changes" && <Button small onClick={() => specStep(spec.id, { action: "fixReview", kind })}>{t("Fix Findings")}</Button>}
      </div>
      {r && (
        <div className="row small" style={{ gap: 6 }}>
          <span className={cx("chip", r.verdict === "approve" ? "success" : r.verdict === "changes" ? "warning" : undefined)}>
            {r.verdict === "approve" ? t("Reviewer approves") : r.verdict === "changes" ? t("Changes needed") : t("No verdict")}
          </span>
          <button className="link small" onClick={() => openFile(r.path)}>{r.path.split("/").pop()}</button>
        </div>
      )}
      {r?.stale && <span className="small c-warning">{t("The plan changed after this review.")}</span>}
    </section>
  );

  const findings = (phase: "requirements" | "tasks") => {
    const list = spec.findings.filter((f) => f.phase === phase);
    if (!list.length) return null;
    return (
      <section>
        <h4>{t("Findings")}</h4>
        {list.map((f) => (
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
    );
  };

  const taskList = (runnable: boolean) => (
    <section>
      <h4>{t("Tasks")} {spec.tasks.filter((x) => x.done).length}/{spec.tasks.length}</h4>
      {spec.tasks.map((task) => (
        <div key={task.id} className="row" style={{ paddingLeft: task.depth * 16, minHeight: 24 }}>
          <Check on={task.done} onChange={(v) => apply(attempt(() => api.specSetTask(root, spec.id, task.line, v)))} />
          <span className={cx("grow small", task.done && "subtle")} title={task.details.join("\n")}>{task.id} {task.title}</span>
          {runnable && !task.done && <IconButton icon="run-play" size="small" tone="success" title={t("Start Task")} onClick={() => specStep(spec.id, { action: "run", task: task.id })} />}
        </div>
      ))}
    </section>
  );

  // Main pane: the document the step is about.
  const doc: { text?: string | null; path?: string; empty: string } =
    step === "functional" ? { text: spec.documents.requirements, path: `${spec.id}/requirements.md`, empty: "No functional spec yet" }
    : step === "technical" ? { text: kiss.tech, path: kiss.techPath, empty: "No technical spec yet" }
    : step === "plan" || step === "implement" ? { text: spec.documents.tasks, path: `${spec.id}/tasks.md`, empty: "No plan yet" }
    : step === "review" ? { text: kiss.planReview?.text ?? spec.documents.tasks, path: kiss.planReview?.path ?? `${spec.id}/tasks.md`, empty: "No plan yet" }
    : step === "final" ? { text: kiss.codeReview?.text, path: kiss.codeReview?.path, empty: "No review of the implementation yet" }
    : { empty: "" };

  let actions: React.ReactNode = null;
  if (step === "functional") {
    actions = (
      <>
        <section>
          <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
            {approval("functional", "Approve")}
            <Button small disabled={!spec.documents.requirements} onClick={() => reviseDoc("Functional Spec", (feedback) => specStep(spec.id, { action: "revise", phase: "requirements", feedback }))}>{t("Revise…")}</Button>
            <Button small icon="ai" onClick={() => specStep(spec.id, { action: "requirements", clarify: true })}>{spec.documents.requirements ? t("Regenerate") : t("Generate")}</Button>
          </div>
        </section>
        {findings("requirements")}
        {spec.traces.length > 0 && (
          <section>
            <h4>{t("Acceptance Criteria")}</h4>
            {spec.traces.map((tr) => (
              <div key={tr.criterion.id} className="row small" title={tr.criterion.text}>
                <span className={`dot ${tr.state === "done" ? "done" : tr.state === "uncovered" ? "error" : "running"}`} style={{ animation: "none" }} />
                <span className="mono">{tr.criterion.id}</span>
                <span className="ellipsis subtle grow">{tr.criterion.text}</span>
              </div>
            ))}
          </section>
        )}
      </>
    );
  } else if (step === "technical") {
    actions = (
      <section>
        <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
          {approval("technical", "Approve for this Spec")}
          <Button small disabled={!kiss.tech} onClick={() => reviseDoc("Technical Spec", (feedback) => specStep(spec.id, { action: "reviseTechnical", feedback }))}>{t("Revise…")}</Button>
          <Button small icon="ai" onClick={() => specStep(spec.id, { action: "technical" })}>{kiss.tech ? t("Check and Update") : t("Generate")}</Button>
        </div>
        <span className="small subtle">{t("Steps 1 and 2 run in parallel. The plan starts when both are approved.")}</span>
      </section>
    );
  } else if (step === "plan") {
    actions = (
      <>
        <section>
          <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
            <Button small variant={spec.documents.tasks ? undefined : "primary"} icon="ai" disabled={blocked} onClick={() => specStep(spec.id, { action: "plan" })}>{spec.documents.tasks ? t("Regenerate") : t("Generate Plan")}</Button>
            <Button small disabled={!spec.documents.tasks} onClick={() => reviseDoc("Plan", (feedback) => specStep(spec.id, { action: "revise", phase: "tasks", feedback }))}>{t("Revise…")}</Button>
          </div>
          {blocked && <span className="small subtle">{t("Approve the functional and the technical spec first.")}</span>}
        </section>
        {findings("tasks")}
      </>
    );
  } else if (step === "review") {
    actions = (
      <>
        {reviewPanel("plan", kiss.planReview)}
        <section>
          <h4>{t("Your Approval")}</h4>
          <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
            {approval("review", "Approve Plan")}
            <Button small onClick={() => openFile(`${spec.id}/tasks.md`)}>{t("Open Plan")}</Button>
          </div>
          {!kiss.planReview && st === "draft" && <span className="small subtle">{t("Tip: let an agent review the plan before you approve it.")}</span>}
        </section>
        {findings("tasks")}
      </>
    );
  } else if (step === "implement") {
    actions = (
      <>
        <section>
          <Button small variant="primary" icon="run-all" disabled={blocked || st === "done"} onClick={() => specStep(spec.id, { action: "implement" })}>{t("Implement and Test")}</Button>
          <span className="small subtle">{t("The agent works through the tasks, runs the tests after each one and the whole suite at the end.")}</span>
        </section>
        {spec.tasks.length > 0 && taskList(!blocked)}
      </>
    );
  } else if (step === "final") {
    actions = (
      <>
        {reviewPanel("code", kiss.codeReview)}
        <section>
          <h4>{t("Your Approval")}</h4>
          <div className="row">{approval("final", "Final Approval")}</div>
        </section>
      </>
    );
  }

  return (
    <div className="editor-body">
      <div className="toolbar" style={{ borderBottom: "1px solid var(--border)", gap: 4 }}>
        <Icon name="documentation" />
        <span style={{ fontWeight: 600 }} className="ellipsis">{spec.name}</span>
        {kiss.iteration > 1 && <span className="chip">{t("Iteration")} {kiss.iteration}</span>}
        {spec.record.issue && <a className="chip" href={spec.record.issue.url} target="_blank" rel="noreferrer" title={spec.record.issue.title}>#{spec.record.issue.number}</a>}
        {stage && <TurnPill progress={progress} />}
        <span className="grow" />
        <Check on={spec.record.guided} label={t("Guided")} onChange={(v) => apply(attempt(() => api.specSetGuided(root, spec.id, v)))} />
        <IconButton icon="delete" title={t("Delete Spec…")} onClick={() => deleteSpec(spec)} />
        <IconButton icon="edit" title={t("Open in Editor")} disabled={!doc.path || !doc.text} onClick={() => doc.path && openFile(doc.path)} />
        {stage}
      </div>
      {stage ? <SpecTrack progress={progress} selected={step} onPick={(s) => setPicked(s as KissStep)} /> : <div className="steps kiss-steps" role="tablist" aria-label={t("KissSDD steps")}>
        <div className="kiss-parallel">
          {STEPS.slice(0, 2).map((s, i) => (
            <button key={s.step} role="tab" aria-selected={step === s.step} className={cx("step", step === s.step && "current", state(s.step))} onClick={() => setPicked(s.step)}>
              <StepDot n={i + 1} state={state(s.step)} />{t(s.title)}
              {state(s.step) === "changed" && <Icon name="warning" size={12} title={t("Changed after approval")} />}
            </button>
          ))}
        </div>
        {STEPS.slice(2).map((s, i) => (
          <span key={s.step} className="row" style={{ gap: 2 }}>
            <Icon name="chevron-right" size={12} className="subtle" />
            <button role="tab" aria-selected={step === s.step} className={cx("step", step === s.step && "current", state(s.step))} onClick={() => setPicked(s.step)}>
              <StepDot n={i + 3} state={state(s.step)} />{t(s.title)}
              {state(s.step) === "changed" && <Icon name="warning" size={12} title={t("Changed after approval")} />}
            </button>
          </span>
        ))}
        <span className="kiss-loop small subtle" title={t("After completion the next iteration starts at step 1.")}><Icon name="refresh" size={12} /></span>
      </div>}
      <div className="row fill spec-main" style={{ alignItems: "stretch" }}>
        <div className="col fill">
          {st === "changed" && <div className="banner warning"><Icon name="warning" /><span className="grow">{step === "technical" ? t("The technical spec changed after you approved it for this spec. Review and approve it again.") : t("The document changed after approval. Review and approve it again.")}</span></div>}
          {step === "complete" ? <Completion spec={spec} /> : doc.text ? <Markdown text={doc.text} /> : (
            <Empty title={t(doc.empty)}><span className="subtle">{t(info.about)}</span></Empty>
          )}
        </div>
        <aside className="spec-side">
          <section className="spec-about">
            <div className="row" style={{ gap: 6 }}>
              <h4 className="grow">{STEPS.indexOf(info) + 1}. {t(info.title)}</h4>
              <span className="chip">{info.who === "ai" ? t("AI") : t("Human + AI")}</span>
            </div>
            <span className="small subtle">{t(info.about)}</span>
          </section>
          {actions}
          <section className="spec-idea">
            <h4>{t("Idea")}</h4>
            <div className="small muted selectable" style={{ whiteSpace: "pre-wrap" }}>{spec.record.idea}</div>
          </section>
        </aside>
      </div>
    </div>
  );
}

/** Step 7: commit and push everything, close the issue, then start the next iteration. */
function Completion({ spec }: { spec: SpecView }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const git = useStore((s) => s.git);
  const defaultAgent = useStore((s) => s.prefs.defaultAgent);
  const kiss = spec.kiss!;
  const issue = spec.record.issue;
  const state = kiss.steps.find((x) => x.step === "complete")!.state;
  const [message, setMessage] = useState(() => `${spec.name}${issue ? `\n\nCloses #${issue.number}` : ""}`);
  const [closeIssue, setCloseIssue] = useState(true);
  const [busy, setBusy] = useState<"commit" | "generate" | null>(null);

  const generate = async () => {
    setBusy("generate");
    const msg = await attempt(() => api.gitGenerateMessage(root, defaultAgent as AgentKind), "Can't generate a commit message");
    setBusy(null);
    if (msg) setMessage(`${msg.trim()}${issue && !msg.includes(`#${issue.number}`) ? `\n\nCloses #${issue.number}` : ""}`);
  };
  const finish = async () => {
    setBusy("commit");
    const ok = await attempt(async () => {
      if (git?.changes.length) {
        await api.gitStageAll(root);
        await api.gitOp(root, { op: "commit", message: message.trim(), amend: false });
      }
      const g = get().git;
      await api.gitOp(root, { op: "push", branch: g?.branch ?? "", setUpstream: !g?.upstream });
      return true;
    }, "Commit and push failed");
    refreshGit();
    if (!ok) return setBusy(null);
    if (issue && closeIssue) {
      const head = (await api.gitLog(root, undefined, 1).catch(() => []))[0];
      const comment = `${t("Done in")} ${head ? head.hash.slice(0, 10) : t("the latest commit")} (${t("spec")} “${spec.name}”).`;
      const closed = await attempt(() => api.ciCloseIssue(root, issue.number, comment).then(() => true), "Can't close the issue");
      if (closed) notify("success", `${t("Closed issue")} #${issue.number}`);
    }
    const s = await attempt(() => api.specStepApprove(root, spec.id, "complete"));
    if (s) putSpec(s);
    setBusy(null);
    notify("success", t("Spec completed"), spec.name);
  };
  const next = async () => {
    const s = await attempt(() => api.specNextIteration(root, spec.id), "Can't start the next iteration");
    if (s) putSpec(s);
  };

  if (state === "blocked") return <Empty title={t("Not ready yet")}><span className="subtle">{t("Completion opens after the final approval.")}</span></Empty>;
  return (
    <div className="col kiss-complete">
      {state === "done" ? (
        <div className="banner success"><Icon name="green-check" /><span className="grow">{t("Iteration")} {kiss.iteration} {t("is complete.")}</span></div>
      ) : (
        <>
          <h3>{t("Commit and Push")}</h3>
          <span className="small subtle">{git?.changes.length ?? 0} {t("changed files on")} <span className="mono">{git?.branch}</span>{issue && <> · {t("issue")} #{issue.number} {issue.title}</>}</span>
          <textarea className="field mono" rows={7} value={message} onChange={(e) => setMessage(e.target.value)} />
          <div className="row" style={{ gap: 8 }}>
            <Button small icon="ai" disabled={!!busy} onClick={generate}>{busy === "generate" ? t("Generating…") : t("Generate Message")}</Button>
            {issue && <Check on={closeIssue} onChange={setCloseIssue} label={`${t("Close issue")} #${issue.number}`} />}
            <span className="grow" />
            <Button variant="primary" disabled={!!busy || !message.trim()} onClick={finish}>{busy === "commit" ? t("Committing…") : t("Commit and Push")}</Button>
          </div>
        </>
      )}
      <div className="row" style={{ gap: 8, marginTop: 12 }}>
        <Button icon="refresh" disabled={state !== "done"} onClick={next}>{t("Start Next Iteration")}</Button>
        <span className="small subtle">{t("Back to step 1: revise the specs, the approvals start over, the reviews move to the history.")}</span>
      </div>
    </div>
  );
}
