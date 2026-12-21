// Progress of a spec as a row of steps, the same for guided (KissSDD) and free specs.
import type { SpecView, StepState } from "../../lib/ipc";

export interface TrackStep { id: string; title: string; state: StepState; /** Runs in parallel to the step before. */ parallel?: boolean }
export interface Progress {
  steps: TrackStep[];
  /** Index of the step to work on; -1 once everything is done. */
  current: number;
  done: number;
  /** Who moves next: you (review, approve, commit) or the agent (write, implement). */
  turn: "you" | "agent" | null;
}

export const KISS_TITLES: Record<string, string> = {
  functional: "Functional Spec", technical: "Technical Spec", plan: "Plan", review: "Review", implement: "Implement", final: "Final Review", complete: "Complete",
};
const FREE = [["requirements", "Requirements"], ["design", "Design"], ["tasks", "Tasks"]] as const;
/** Steps that end with a human decision even before there is a document. */
const HUMAN = new Set(["review", "final", "complete"]);

export function progressOf(spec: Pick<SpecView, "record" | "kiss" | "status" | "tasks" | "complete">): Progress {
  let steps: TrackStep[];
  if (spec.record.guided && spec.kiss) {
    steps = spec.kiss.steps.map((s) => ({ id: s.step, title: KISS_TITLES[s.step], state: s.state, parallel: s.step === "technical" }));
  } else {
    let open = false;
    steps = FREE.map(([id, title]) => {
      const s = spec.status[id];
      const state: StepState = open ? "blocked" : s === "approved" ? "done" : s === "missing" ? "todo" : s;
      open ||= s !== "approved";
      return { id, title, state };
    });
    // The free flow has no step of its own for the implementation; its tasks are the last one.
    steps.push({ id: "implement", title: "Implement", state: open ? "blocked" : spec.complete ? "done" : "todo" });
  }
  const current = steps.findIndex((s) => s.state !== "done");
  const step = steps[current];
  return {
    steps, current,
    done: steps.filter((s) => s.state === "done").length,
    turn: !step ? null : step.state === "draft" || step.state === "changed" || HUMAN.has(step.id) ? "you" : "agent",
  };
}
