import type { Job } from "../../lib/ipc";
import { Icon, cx } from "../../ui";
import { useT } from "../../lib/i18n";
import { statusIcon } from "./status";

// Fixed geometry keeps connectors straight without measuring the DOM.
const NODE_W = 188, NODE_H = 30, ROW_GAP = 10, COL_GAP = 52, HEAD_H = 28, PAD = 14;

const FAILED = ["failed", "failure", "timed_out"];
/** Worst status wins, like GitLab's stage badge (allowed failures don't count). */
export function stageStatus(jobs: Job[]): string {
  const s = new Set(jobs.map((j) => j.status));
  for (const c of ["failed", "failure", "running", "in_progress", "pending", "queued", "created", "canceled", "cancelled", "manual", "skipped"]) {
    if (!s.has(c)) continue;
    if (FAILED.includes(c) && jobs.every((j) => !FAILED.includes(j.status) || j.allowFailure)) continue;
    return c;
  }
  return s.has("success") ? "success" : [...s][0] ?? "unknown";
}

export function statusTone(s: string): string {
  if (["success", "passed", "completed"].includes(s)) return "ok";
  if (FAILED.includes(s)) return "fail";
  if (["running", "in_progress"].includes(s)) return "run";
  if (s === "manual") return "manual";
  if (["canceled", "cancelled", "skipped", "canceling"].includes(s)) return "off";
  return "wait";
}

const fmt = (d?: number | null) => (d == null ? "" : d < 60 ? `${Math.round(d)} s` : `${Math.floor(d / 60)} min ${Math.round(d % 60)} s`);

/** Pipeline as a graph: one column per stage, job nodes, a bus between consecutive stages. */
export function PipelineGraph({ jobs, selected, onSelect, onRetry, onPlay }: {
  jobs: Job[]; selected?: number; onSelect: (j: Job) => void; onRetry?: (j: Job) => void; onPlay?: (j: Job) => void;
}) {
  const t = useT();
  const stages: { name: string; jobs: Job[] }[] = [];
  for (const j of jobs) {
    const st = stages.find((x) => x.name === j.stage);
    if (st) st.jobs.push(j);
    else stages.push({ name: j.stage, jobs: [j] });
  }
  const x = (si: number) => PAD + si * (NODE_W + COL_GAP);
  const y = (ji: number) => PAD + HEAD_H + ji * (NODE_H + ROW_GAP);
  const rows = Math.max(1, ...stages.map((s) => s.jobs.length));
  const width = PAD * 2 + stages.length * NODE_W + Math.max(0, stages.length - 1) * COL_GAP;
  const height = y(rows) - ROW_GAP + PAD;

  const paths: string[] = [];
  for (let si = 0; si < stages.length - 1; si++) {
    const bus = x(si) + NODE_W + COL_GAP / 2;
    const left = stages[si].jobs.map((_, ji) => y(ji) + NODE_H / 2);
    const right = stages[si + 1].jobs.map((_, ji) => y(ji) + NODE_H / 2);
    left.forEach((cy) => paths.push(`M${x(si) + NODE_W} ${cy}H${bus}`));
    const ys = [...left, ...right];
    paths.push(`M${bus} ${Math.min(...ys)}V${Math.max(...ys)}`);
    right.forEach((cy) => paths.push(`M${bus} ${cy}H${x(si + 1)}`));
  }

  if (!jobs.length) return <div className="pg-empty subtle">{t("No jobs")}</div>;
  return (
    <div className="pg-scroll">
      <div className="pg-canvas" style={{ width, height }}>
        <svg className="pg-lines" width={width} height={height}>
          {paths.map((d, i) => <path key={i} d={d} />)}
        </svg>
        {stages.map((st, si) => {
          const ss = stageStatus(st.jobs);
          return (
            <div key={st.name}>
              <div className="pg-stage" style={{ left: x(si), top: PAD, width: NODE_W }}>
                <Icon name={statusIcon(ss)} size={14} />
                <span className="ellipsis">{st.name}</span>
              </div>
              {st.jobs.map((j, ji) => {
                const tone = statusTone(j.status);
                const retry = onRetry && (tone === "fail" || tone === "off" || tone === "ok");
                return (
                  <div
                    key={j.id}
                    className={cx("pg-node", `t-${tone}`, selected === j.id && "selected")}
                    style={{ left: x(si), top: y(ji), width: NODE_W, height: NODE_H }}
                    title={`${j.name} – ${j.status}${j.duration != null ? ` · ${fmt(j.duration)}` : ""}\n${t("Click for the log")}`}
                    onClick={() => onSelect(j)}
                  >
                    <Icon name={statusIcon(j.status)} size={14} />
                    <span className="ellipsis grow">{j.name}</span>
                    {j.allowFailure && FAILED.includes(j.status) && <Icon name="warning" size={12} title={t("allowed to fail")} />}
                    {j.status === "manual" && onPlay ? (
                      <button className="pg-act manual" title={t("Start manual job")} onClick={(e) => { e.stopPropagation(); onPlay(j); }}><Icon name="run-play" size={12} /></button>
                    ) : retry ? (
                      <button className={cx("pg-act", tone === "ok" && "hover-only")} title={t("Retry Job")} onClick={(e) => { e.stopPropagation(); onRetry!(j); }}><Icon name="rerun" size={12} /></button>
                    ) : null}
                  </div>
                );
              })}
            </div>
          );
        })}
      </div>
    </div>
  );
}
