import { set } from "../../lib/store";
import { Button, Icon, IconButton, useMenu } from "../../ui";
import { useT } from "../../lib/i18n";
import { deleteSpec, openSpec, reloadSpecs, specStep, useSpecs } from "../specs/specState";
import { KISS_TITLES, progressOf, type Progress } from "../specs/progress";
import { SpecSegments, SpecTrack, TurnPill } from "../specs/SpecTrack";

const INTRO: Progress = {
  steps: Object.entries(KISS_TITLES).map(([id, title], i) => ({ id, title, state: i ? "blocked" : "todo", parallel: id === "technical" })),
  current: 0, done: 0, turn: null,
};

/** All specs of the project with their progress; without any, how spec-driven development works. */
export function SpecBoard() {
  const t = useT();
  const specs = useSpecs();
  const menu = useMenu();
  const create = () => set({ dialog: { kind: "newSpec" } });
  return (
    <div className="col fill">
      <header className="stage-head">
        <Icon name="documentation" size={20} />
        <h2 className="grow">{t("Specs")}</h2>
        <IconButton icon="list-files" title={t("Generate Steering Documents")} onClick={() => specStep(undefined, { action: "steering" })} />
        <IconButton icon="refresh" title={t("Refresh")} onClick={reloadSpecs} />
        <Button small icon="add" onClick={create}>{t("New Spec…")}</Button>
      </header>
      {specs && !specs.length ? (
        <div className="spec-intro">
          <h1>{t("From idea to commit, one approved step at a time")}</h1>
          <p>{t("Describe a feature or pick an issue; the agent guides it from spec to commit, you approve each step.")}</p>
          <SpecTrack progress={INTRO} />
          <Button variant="primary" onClick={create}>{t("New Spec…")}</Button>
        </div>
      ) : (
        <div className="spec-board">
          {specs?.map((s) => {
            const p = progressOf(s);
            const issues = s.findings.filter((f) => f.severity === "issue").length;
            return (
              <button key={s.id} className="spec-card" onClick={() => openSpec(s)}
                onContextMenu={(e) => { e.preventDefault(); menu(e, [
                  { label: t("Open"), icon: "documentation", run: () => openSpec(s) },
                  { separator: true },
                  { label: t("Delete…"), icon: "delete", danger: true, run: () => deleteSpec(s) },
                ]); }}>
                <span className="row spec-card-head">
                  <strong className="ellipsis">{s.name}</strong>
                  {s.record.issue && <span className="subtle">#{s.record.issue.number}</span>}
                  <span className="grow" />
                  <TurnPill progress={p} />
                </span>
                <span className="spec-card-idea">{s.record.idea}</span>
                <SpecSummary progress={p} tasks={s.tasks.length ? `${s.tasks.filter((x) => x.done).length}/${s.tasks.length} ${t("tasks")}` : ""} issues={issues ? `${issues} ${t("issues")}` : ""} />
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

function SpecSummary({ progress, tasks, issues }: { progress: Progress; tasks: string; issues: string }) {
  const t = useT();
  const now = progress.steps[progress.current];
  return (
    <span className="spec-card-foot">
      <SpecSegments progress={progress} wide />
      <span className="row small subtle">
        <span>{now ? `${progress.current + 1}. ${t(now.title)}` : t("Complete")}</span>
        {tasks && <span>· {tasks}</span>}
        {issues && <span className="c-warning">· {issues}</span>}
      </span>
    </span>
  );
}
