import type { AgentStatus, RunView } from "../../lib/ipc";
import { t } from "../../lib/i18n";

export function statusLabel(s: AgentStatus): string {
  return { running: t("Running"), needsInput: t("Needs input"), blocked: t("Blocked"), done: t("Done"), idle: t("Idle"), inactive: t("Inactive") }[s];
}

export function dotClass(r: RunView): string {
  if (r.error) return "error";
  return r.status;
}

export function elapsed(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ${s % 60}s`;
  const h = Math.floor(m / 60);
  return `${h}h ${m % 60}m`;
}

/** Time the current turn has been running, or how long the session has been in its state. */
export function turnTime(r: RunView, now: number): string {
  if (r.status === "running" && r.clock.turnStarted) return elapsed(now - r.clock.turnStarted);
  if (r.clock.lastTurnMs) return elapsed(r.clock.lastTurnMs);
  return "";
}
