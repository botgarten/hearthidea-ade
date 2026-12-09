import { useEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type CIRemoteInfo, type Job, type Pipeline } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { attempt, sendToAgent, sideOf } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Dialog, Empty, Icon, IconButton, Split, cx } from "../../ui";
import { useT } from "../../lib/i18n";
import { statusIcon } from "./status";
import { PipelineGraph } from "./PipelineGraph";


/** CI/CD tool window: GitLab pipelines / GitHub Actions runs of the current branch, jobs and logs. */
export default function CIView() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const branch = useStore((s) => s.git?.branch);
  const [remote, setRemote] = useState<CIRemoteInfo | null | undefined>(undefined);
  const [allBranches, setAll] = useState(false);
  const [pipelines, setPipelines] = useState<Pipeline[] | null>(null);
  const [sel, setSel] = useState<number | null>(null);
  const [jobs, setJobs] = useState<Job[]>([]);
  const [job, setJob] = useState<Job | null>(null);
  const [log, setLog] = useState("");
  const [error, setError] = useState<string | null>(null);
  const load = () => {
    setError(null);
    api.ciPipelines(root, allBranches ? undefined : branch).then(setPipelines, (e) => setError(String(e.message ?? e)));
  };
  useEffect(() => { api.ciRemote(root).then(setRemote, () => setRemote(null)); }, [root]);
  useEffect(() => {
    if (!remote?.hasReadToken) return;
    load();
    const i = setInterval(load, 20000);
    return () => clearInterval(i);
  }, [remote, branch, allBranches]);
  const current = pipelines?.find((p) => p.id === sel) ?? pipelines?.[0];
  useEffect(() => {
    if (!current) return setJobs([]);
    api.ciJobs(root, current.id).then(setJobs).catch(() => setJobs([]));
  }, [current?.id, current?.status]);
  useEffect(() => {
    const q = import.meta.env.DEV ? new URLSearchParams(location.search).get("cijob") : null;
    if (q && !job) setJob(jobs.find((j) => String(j.id) === q) ?? null);
  }, [jobs]);
  useEffect(() => {
    if (!job) return setLog("");
    api.ciLog(root, job.id).then(setLog).catch((e) => setLog(String(e.message ?? e)));
  }, [job?.id, job?.status]);
  const wide = useStore((s) => (s.layout.sides.ci ?? "bottom") === "bottom") && sideOf("ci") === "bottom";
  const action = (a: Record<string, unknown>) => attempt(() => api.ciAction(root, a), "CI action failed").then(load);

  const [view, setView] = useState<"graph" | "list">(() => (localStorage.getItem("hearth2:ciView") === "list" ? "list" : "graph"));
  const changeView = (v: "graph" | "list") => { setView(v); localStorage.setItem("hearth2:ciView", v); };
  // Jump to the end of a freshly loaded log, where failures are.
  const consoleRef = useRef<HTMLPreElement | null>(null);
  useEffect(() => {
    requestAnimationFrame(() => { const el = consoleRef.current; if (el) el.scrollTop = el.scrollHeight; });
  }, [log, job?.id]);
  const logPanel = (inDialog: boolean) => (
    <div className="col fill">
      {!job ? <Empty title={t("Select a job")} /> : (
        <>
          <div className="toolbar" style={{ borderBottom: "1px solid var(--border)" }}>
            <Icon name={statusIcon(job.status)} />
            <span style={{ fontWeight: 600 }}>{job.name}</span>
            <span className="subtle small">{job.stage}</span>
            <span className="grow" />
            {(job.status === "failed" || job.status === "failure") && (
              <IconButton icon="ai" title={t("Fix with Agent")} onClick={() => sendToAgent(`The CI job "${job.name}" (stage ${job.stage}) failed. Here is the end of its log. Find the cause and fix it:\n\n${log.split("\n").slice(-80).join("\n")}`)} />
            )}
            <IconButton icon="rerun" title={t("Retry Job")} disabled={!remote?.hasWriteToken} onClick={() => action({ action: "retryJob", id: job.id })} />
            {job.webUrl && <IconButton icon="external-link" title={t("Open in Browser")} onClick={() => openUrl(job.webUrl!)} />}
            {!inDialog && <IconButton icon="close" title={t("Close")} onClick={() => setJob(null)} />}
          </div>
          <pre className="console" ref={consoleRef}>{!log && <span className="subtle">{t("Loading…")}</span>}{log.split("\n").slice(-3000).map((l, i) => <div key={i} className={/error|failed|FAIL/i.test(l) ? "err" : undefined}>{l || " "}</div>)}</pre>
        </>
      )}
    </div>
  );

  const graph = (
    <PipelineGraph
      jobs={jobs}
      selected={job?.id}
      onSelect={setJob}
      onRetry={remote?.hasWriteToken ? (j) => action({ action: "retryJob", id: j.id }) : undefined}
      onPlay={remote?.hasWriteToken ? (j) => action({ action: "playJob", id: j.id }) : undefined}
    />
  );

  if (remote === undefined) return <ToolWindow id="ci" title="CI/CD"><div className="fill" /></ToolWindow>;
  return (
    <ToolWindow
      id="ci"
      title="CI/CD"
      actions={remote?.hasReadToken ? (
        <>
          <IconButton icon="filter" title={t("All Branches")} pressed={allBranches} onClick={() => setAll(!allBranches)} />
          <IconButton icon="run-play" title={t("Run Pipeline")} disabled={!remote.hasWriteToken || !branch} onClick={() => action({ action: "run", ref: branch })} />
          <IconButton icon="refresh" title={t("Refresh")} onClick={load} />
          <IconButton icon="external-link" title={t("Open in Browser")} onClick={() => openUrl(remote.pipelinesPage)} />
          <IconButton icon="settings" title={t("Access Tokens…")} onClick={() => set({ dialog: { kind: "ciToken", data: remote } })} />
        </>
      ) : undefined}
    >
      {!remote ? (
        <Empty title={t("No GitHub or GitLab remote")} />
      ) : !remote.hasReadToken ? (
        <Empty title={`${t("Connect to")} ${remote.provider}`}>
          <span className="subtle">{remote.path}</span>
          <button className="btn primary" style={{ marginTop: 8 }} onClick={() => set({ dialog: { kind: "ciToken", data: remote } })}>{t("Add Token…")}</button>
        </Empty>
      ) : (
        <Split dir={wide ? "h" : "v"} initial={wide ? 420 : 220} min={wide ? 260 : 100} storageKey={wide ? "ci-wide" : "ci"}>
          <div className="col fill">
            {error && <div className="banner error"><Icon name="error" /><span className="grow">{error}</span></div>}
            <div className="tree fill">
              {pipelines?.length === 0 && <Empty title={t("No pipelines")} />}
              {pipelines?.map((p) => (
                <div key={p.id} className={cx("tree-row", current?.id === p.id && "selected")} onClick={() => { setSel(p.id); setJob(null); }}>
                  <Icon name={statusIcon(p.status)} />
                  <span>#{p.iid || p.id}</span>
                  <span className="ellipsis">{p.name ?? p.ref}</span>
                  <span className="subtle small">{p.ref} · {p.sha.slice(0, 8)} · {p.source}</span>
                  <span className="grow" />
                  <span className="subtle small">{p.createdAt ? new Date(p.createdAt).toLocaleString() : ""}</span>
                </div>
              ))}
            </div>
          </div>
          <div className="col fill">
            {current && (
              <div className="ci-head">
                <Icon name={statusIcon(current.status)} />
                <span style={{ fontWeight: 600 }}>#{current.iid || current.id}</span>
                <span className="ellipsis subtle">{current.name ?? current.ref}</span>
                <button className="btn small" disabled={!remote.hasWriteToken} onClick={() => action({ action: "retryPipeline", id: current.id })}>{t("Retry")}</button>
                <button className="btn small" disabled={!remote.hasWriteToken} onClick={() => action({ action: "cancelPipeline", id: current.id })}>{t("Cancel")}</button>
                <span className="seg" role="radiogroup" aria-label={t("View")}>
                  <button className={cx(view === "graph" && "on")} onClick={() => changeView("graph")}><Icon name="pipeline" size={14} />{t("Graph")}</button>
                  <button className={cx(view === "list" && "on")} onClick={() => changeView("list")}><Icon name="list-files" size={14} />{t("List")}</button>
                </span>
              </div>
            )}
            {view === "graph" ? (
              <>
                {graph}
                {job && (
                  <Dialog title={`${job.stage} › ${job.name}`} onClose={() => setJob(null)} className="ci-log-dialog" bodyClassName="ci-log-body">
                    {logPanel(true)}
                  </Dialog>
                )}
              </>
            ) : (
              <Split dir="h" initial={280} min={160} storageKey="ci-jobs">
                <div className="tree fill">
                  {[...new Set(jobs.map((j) => j.stage))].map((stage) => (
                    <div key={stage}>
                      <div className="menu-header">{stage}</div>
                      {jobs.filter((j) => j.stage === stage).map((j) => (
                        <div key={j.id} className={cx("tree-row", job?.id === j.id && "selected")} onClick={() => setJob(j)}>
                          <Icon name={statusIcon(j.status)} />
                          <span className="ellipsis grow">{j.name}</span>
                          {j.allowFailure && <span className="subtle small">{t("allowed to fail")}</span>}
                          {j.duration != null && <span className="subtle small">{Math.round(j.duration)} s</span>}
                        </div>
                      ))}
                    </div>
                  ))}
                </div>
                {logPanel(false)}
              </Split>
            )}
          </div>
        </Split>
      )}
    </ToolWindow>
  );
}
