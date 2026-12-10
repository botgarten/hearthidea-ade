import { useEffect, useState } from "react";
import { api, type BuildProject, type BuildRunView, type BuildTask } from "../../lib/ipc";
import { attempt, notify, onFiles, showToolWindow } from "../../lib/actions";
import { get, set, useStore } from "../../lib/store";
import { t } from "../../lib/i18n";

const cache = new Map<string, BuildProject[]>();
const subs = new Set<() => void>();
const BUILD_FILES = /(^|\/)(pom\.xml|build\.gradle(\.kts)?|package\.json|go\.mod|Makefile|makefile|\.hearth\/tasks\.json|application\.(properties|ya?ml))$/;

export async function rescan(root: string) {
  const p = await api.buildScan(root).catch(() => [] as BuildProject[]);
  cache.set(root, p);
  subs.forEach((f) => f());
  return p;
}

/** Detected build projects of the open project (rescanned when build files change). */
export function useBuildProjects(): { projects: BuildProject[]; loading: boolean; refresh: () => void } {
  const root = useStore((s) => s.project?.root ?? "");
  const [, tick] = useState(0);
  useEffect(() => {
    const f = () => tick((n) => n + 1);
    subs.add(f);
    if (root && !cache.has(root)) rescan(root);
    const off = onFiles((paths) => paths.some((p) => BUILD_FILES.test(p)) && rescan(root));
    return () => {
      subs.delete(f);
      off();
    };
  }, [root]);
  return { projects: cache.get(root) ?? [], loading: !cache.has(root), refresh: () => rescan(root) };
}

/** Spring Boot's own run task (`spring-boot:run`, `bootRun`): the app the Spring view reads. */
export const isSpringRun = (t: BuildTask) => t.kind === "service" && t.argv.some((a) => a === "spring-boot:run" || a === "bootRun");

export const lastProfile = (taskId: string) => localStorage.getItem(`hearth2:profile:${taskId}`) ?? undefined;
export const rememberProfile = (taskId: string, p?: string) =>
  p ? localStorage.setItem(`hearth2:profile:${taskId}`, p) : localStorage.removeItem(`hearth2:profile:${taskId}`);

/** Starts a task and selects its tab in Run (or its node in Services). */
export async function runTask(task: BuildTask, profile?: string) {
  const root = get().project?.root;
  if (!root) return;
  const prof = profile ?? lastProfile(task.id);
  const id = await attempt(() => api.buildStart(root, task.id, prof), t("Can't start the task"));
  if (!id) return;
  localStorage.setItem(`hearth2:lastTask:${root}`, task.id);
  set({ activeBuild: id });
  showToolWindow(task.kind === "service" ? "services" : "run");
}

export function rerun(run: BuildRunView) {
  const go = () => runTask(run.task);
  if (run.state.state === "running") {
    api.buildStop(run.id).then(() => setTimeout(go, 600));
  } else go();
}

export function stop(run: BuildRunView) {
  api.buildStop(run.id).catch((e) => notify("error", t("Can't stop"), String(e.message ?? e)));
}

export function runIcon(r?: BuildRunView): "run-play" | "test-passed" | "test-failed" | "stop" | "services" {
  if (!r) return "run-play";
  switch (r.state.state) {
    case "running": return "run-play";
    case "succeeded": return "test-passed";
    case "failed": return "test-failed";
    default: return "stop";
  }
}

export function duration(r: BuildRunView, now = Date.now()): string {
  const ms = (r.finished ?? now) - r.started;
  const s = Math.round(ms / 1000);
  return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`;
}
