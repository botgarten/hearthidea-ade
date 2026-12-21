import { Fragment } from "react";
import { Icon, cx } from "../../ui";
import { useT } from "../../lib/i18n";
import type { Progress } from "./progress";

/** The steps of a spec as one line across the stage; done steps are filled, the current one is lit. */
export function SpecTrack({ progress, selected, onPick }: { progress: Progress; selected?: string; onPick?: (id: string) => void }) {
  const t = useT();
  return (
    <div className="track" role="tablist" aria-label={t("Spec steps")}>
      {progress.steps.map((s, i) => (
        <Fragment key={s.id}>
          {i > 0 && <span className={cx("track-line", progress.steps[i - 1].state === "done" && "done", s.parallel && "parallel")} title={s.parallel ? t("Runs in parallel") : undefined} />}
          <button role="tab" aria-selected={selected === s.id} disabled={!onPick} title={t(s.title)}
            className={cx("track-step", s.state, i === progress.current && "now", selected === s.id && "selected")} onClick={() => onPick?.(s.id)}>
            <span className="track-dot">{s.state === "done" ? <Icon name="checkmark" size={14} /> : s.state === "changed" ? "!" : i + 1}</span>
            <span className="track-title">{t(s.title)}</span>
          </button>
        </Fragment>
      ))}
    </div>
  );
}

/** Small version for lists: one segment per step. */
export function SpecSegments({ progress, wide }: { progress: Progress; wide?: boolean }) {
  const t = useT();
  return (
    <span className={cx("segments", wide && "wide")} role="img" aria-label={`${progress.done}/${progress.steps.length} ${t("steps done")}`}>
      {progress.steps.map((s, i) => <i key={s.id} className={cx(s.state === "done" && "done", i === progress.current && "now")} />)}
    </span>
  );
}

export function TurnPill({ progress }: { progress: Progress }) {
  const t = useT();
  if (!progress.turn) return <span className="ov-pill b-done">{t("Complete")}</span>;
  return <span className={cx("ov-pill", progress.turn === "you" ? "b-attention" : "b-running")}>{progress.turn === "you" ? t("Your turn") : t("Agent's turn")}</span>;
}
