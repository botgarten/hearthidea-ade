// Containers in the Services tool window: engines and their containers, polled while the
// tool window is open.
import { useCallback, useEffect, useState } from "react";
import { api, type ContainerAction, type ContainerEngine, type ContainerInfo } from "../../lib/ipc";
import { attempt, notify } from "../../lib/actions";
import { confirmDialog } from "../../lib/prompt";
import { t } from "../../lib/i18n";

export interface ContainerState {
  engines: ContainerEngine[];
  limaInstalled: boolean;
  containers: Record<string, ContainerInfo[]>;
  /** Engine id → error of the last listing (daemon gone, permission, …). */
  errors: Record<string, string>;
  loaded: boolean;
}

const EMPTY: ContainerState = { engines: [], limaInstalled: false, containers: {}, errors: {}, loaded: false };

/** Polls engines every 15 s and the containers of running engines every 3 s. */
export function useContainers() {
  const [state, setState] = useState<ContainerState>(EMPTY);
  const [tick, setTick] = useState(0);

  const load = useCallback(async (fresh: boolean) => {
    const res = await api.dockerEngines(fresh).catch(() => null);
    if (!res) return setState((s) => ({ ...s, loaded: true }));
    const lists = await Promise.all(
      res.engines.filter((e) => e.running).map((e) =>
        api.dockerContainers(e.id).then((c) => ({ id: e.id, c, err: undefined }), (err: Error) => ({ id: e.id, c: [] as ContainerInfo[], err: err.message })),
      ),
    );
    setState({
      engines: res.engines,
      limaInstalled: res.limaInstalled,
      containers: Object.fromEntries(lists.map((l) => [l.id, l.c])),
      errors: Object.fromEntries(lists.filter((l) => l.err).map((l) => [l.id, l.err!])),
      loaded: true,
    });
  }, []);

  useEffect(() => {
    let n = 0;
    load(false);
    const timer = setInterval(() => load(++n % 5 === 0), 3000);
    return () => clearInterval(timer);
  }, [load, tick]);

  return { ...state, refresh: () => { load(true); setTick((x) => x + 1); } };
}

export const isRunning = (c: ContainerInfo) => c.state === "running" || c.state === "restarting";

export async function containerAction(engine: string, c: ContainerInfo, action: ContainerAction, done?: () => void) {
  if (action === "remove" && !(await confirmDialog(`${t("Remove container")} ${c.name}?`, isRunning(c) ? t("The container is running and will be stopped.") : undefined, { ok: t("Remove"), danger: true }))) return;
  const ok = await attempt(() => api.dockerAction(engine, c.id, action), `Can't ${action} the container`);
  if (ok !== undefined) done?.();
}

export async function startEngine(e: ContainerEngine, done?: () => void) {
  notify("info", `${t("Starting")} ${e.name}…`, t("The VM needs a moment to boot."));
  const ok = await attempt(() => api.dockerStartEngine(e.id), "Can't start the VM");
  if (ok !== undefined) { notify("success", `${e.name} ${t("started")}`); done?.(); }
}

export async function createLimaDocker(done?: () => void) {
  notify("info", t("Creating a Lima VM with Docker…"), t("The first start downloads an image and takes a few minutes."));
  const ok = await attempt(() => api.dockerCreateLima("docker"), "Can't create the Lima VM");
  if (ok !== undefined) { notify("success", t("Lima VM \"docker\" is running")); done?.(); }
}

/** Splits a command line like a shell does for quotes (no expansion). */
export function splitCommand(line: string): string[] {
  const out: string[] = [];
  const re = /"((?:\\.|[^"\\])*)"|'([^']*)'|(\S+)/g;
  for (const m of line.matchAll(re)) out.push(m[1] !== undefined ? m[1].replace(/\\(.)/g, "$1") : m[2] ?? m[3]);
  return out;
}
