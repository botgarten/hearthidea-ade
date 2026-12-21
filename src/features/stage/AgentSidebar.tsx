import { useEffect, useState } from "react";
import { set, useStore } from "../../lib/store";
import { showStage } from "../../lib/actions";
import { Icon, cx, type IconName } from "../../ui";
import { useT } from "../../lib/i18n";
import { Overview } from "../agents/AgentsView";
import { openSpec, useSpecs } from "../specs/specState";
import { progressOf } from "../specs/progress";
import { SpecSegments } from "../specs/SpecTrack";

/** Left side of the Agents view: new session, specs, and the overview of all sessions. */
export function AgentSidebar() {
  const t = useT();
  const root = useStore((s) => s.project?.root);
  const runs = useStore((s) => s.runs.filter((r) => r.purpose === "session"));
  const selectedRun = useStore((s) => s.selectedRun);
  const stage = useStore((s) => s.stage);
  const specs = useSpecs();
  const busy = runs.some((r) => r.status === "running");
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!busy) return;
    const i = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(i);
  }, [busy]);
  const onSession = stage.view === "session" || stage.view === "journal";
  const nav = (view: "new" | "spec", icon: IconName, label: string, on: boolean, extra?: React.ReactNode) => (
    <button className={cx("side-nav", on && "selected")} aria-current={on || undefined} onClick={() => showStage(view === "spec" ? { view, spec: null } : { view })}>
      <Icon name={icon} /><span className="grow">{label}</span>{extra}
    </button>
  );
  return (
    <nav className="sidebar" aria-label={t("Agents")}>
      <div className="side-navs">
        {nav("new", "add", t("New Session"), stage.view === "new")}
        {nav("spec", "documentation", t("Specs"), stage.view === "spec" && !stage.spec,
          <IconButtonLike title={t("New Spec…")} onClick={() => set({ dialog: { kind: "newSpec" } })} />)}
        {specs?.map((s) => {
          const p = progressOf(s);
          const step = p.steps[p.current];
          return (
            <button key={s.id} className={cx("side-spec", stage.view === "spec" && stage.spec === s.id && "selected", p.turn === "you" && "you")} onClick={() => openSpec(s)}>
              <span className="ellipsis side-spec-name">{s.name}</span>
              <span className="side-spec-meta"><SpecSegments progress={p} /><span className="ellipsis">{step ? t(step.title) : t("Complete")}{p.turn === "you" ? ` · ${t("Your turn")}` : ""}</span></span>
            </button>
          );
        })}
      </div>
      {runs.length
        ? <Overview runs={runs} root={root} now={now} selectedRun={onSession ? selectedRun : null} />
        : <div className="side-none">{t("Your sessions appear here, the ones that need you first.")}</div>}
    </nav>
  );
}

/** An add button inside a nav row (buttons can't nest). */
function IconButtonLike({ title, onClick }: { title: string; onClick: () => void }) {
  return (
    <span role="button" tabIndex={0} className="ib small" title={title} aria-label={title}
      onClick={(e) => { e.stopPropagation(); onClick(); }}
      onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); e.stopPropagation(); onClick(); } }}>
      <Icon name="add" />
    </span>
  );
}
