import { set } from "../../lib/store";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton, cx } from "../../ui";
import { useSpecs, reloadSpecs, specStep, openSpec } from "./specState";
import { useT } from "../../lib/i18n";


export function phaseLabel(p?: string | null) {
  return p === "requirements" ? "Requirements" : p === "design" ? "Design" : p === "tasks" ? "Tasks" : "Complete";
}

/** Specs tool window: spec-driven development (requirements → design → tasks). */
export default function SpecsView() {
  const t = useT();
  const specs = useSpecs();
  const actions = (
    <>
      <IconButton icon="add" title={t("New Spec…")} onClick={() => set({ dialog: { kind: "newSpec" } })} />
      <IconButton icon="documentation" title={t("Generate Steering Documents")} onClick={() => specStep(undefined, { action: "steering" })} />
      <IconButton icon="refresh" title={t("Refresh")} onClick={reloadSpecs} />
    </>
  );
  return (
    <ToolWindow id="specs" title={t("Specs")} actions={actions}>
      {specs && !specs.length ? (
        <Empty title={t("No specs yet")}>
          <span className="subtle">{t("Describe a feature; the agent writes requirements, design and tasks for you to approve.")}</span>
          <button className="btn primary" style={{ marginTop: 8 }} onClick={() => set({ dialog: { kind: "newSpec" } })}>{t("New Spec…")}</button>
        </Empty>
      ) : (
        <div className="tree" role="listbox">
          {specs?.map((s) => {
            const done = s.tasks.filter((x) => x.done).length;
            const issues = s.findings.filter((f) => f.severity === "issue").length;
            return (
              <div key={s.id} role="option" className="agent-row" onClick={() => openSpec(s)}>
                <Icon name={s.complete ? "test-passed" : "documentation"} size={20} />
                <div className="col grow">
                  <span className="ellipsis" style={{ fontWeight: 500 }}>{s.name}</span>
                  <span className="row small subtle">
                    <span className={cx("chip", s.complete && "success")} style={{ height: 16, padding: 0 }}>{t(phaseLabel(s.currentPhase))}</span>
                    {s.tasks.length > 0 && <span>· {done}/{s.tasks.length} {t("tasks")}</span>}
                    {issues > 0 && <span className="c-warning">· {issues} {t("issues")}</span>}
                    <span>· {s.record.kind}</span>
                  </span>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </ToolWindow>
  );
}
