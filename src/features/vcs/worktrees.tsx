// Agents in their own Git worktree: a folder and a branch per session (crates/hearth-git/src/worktree.rs).
import { useEffect, useState } from "react";
import { api, type Worktree } from "../../lib/ipc";
import { get, set, useStore } from "../../lib/store";
import { attempt, notify, openProject } from "../../lib/actions";
import { confirmDialog } from "../../lib/prompt";
import { Button, Icon } from "../../ui";
import { t, useT } from "../../lib/i18n";
import { gitOp } from "./gitActions";

/** A branch name for a task: its first words plus something unique. */
export function branchFor(task: string, now = new Date()): string {
  const words = task.toLowerCase().replace(/ä/g, "ae").replace(/ö/g, "oe").replace(/ü/g, "ue").replace(/ß/g, "ss")
    .normalize("NFD").replace(/[\u0300-\u036f]/g, "").split(/[^a-z0-9]+/).filter(Boolean).slice(0, 4).join("-").slice(0, 32).replace(/-+$/, "");
  const p = (n: number) => String(n).padStart(2, "0");
  return `agent/${words || "session"}-${p(now.getMonth() + 1)}${p(now.getDate())}-${p(now.getHours())}${p(now.getMinutes())}${p(now.getSeconds())}`;
}

export const createWorktree = (root: string, branch: string) => attempt(() => api.worktreeCreate(root, branch), "Can't create the worktree");

export function useWorktrees(): Worktree[] {
  const root = useStore((s) => s.project?.root ?? "");
  const git = useStore((s) => (s.git?.isRepo ? s.git.branch : null));
  const [list, setList] = useState<Worktree[]>([]);
  useEffect(() => {
    let alive = true;
    if (git === null) setList([]);
    else api.worktreeList(root).then((l) => alive && setList(l), () => {});
    return () => { alive = false; };
  }, [root, git]);
  return list;
}

const inside = (dir: string, w: Worktree) => dir === w.path || dir.startsWith(`${w.path}/`);

/** Above a session: which worktree this is, and the way back into the project. */
export function WorktreeBar() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const w = useWorktrees().find((x) => inside(root, x));
  const [busy, setBusy] = useState(false);
  if (!w) return null;
  const home = w.repo + root.slice(w.path.length);
  const merge = async () => {
    if (get().git?.changes.length) return notify("warning", t("Commit the changes in this worktree first."));
    setBusy(true);
    await openProject(home);
    const git = await attempt(() => api.gitSnapshot(home));
    if (!git) return;
    if (git.branch !== w.base) return notify("warning", t("The project is on another branch"), t("Check out {base} first, then merge {branch}.").replace("{base}", w.base).replace("{branch}", w.branch));
    const ok = await gitOp({ op: "merge", branch: w.branch });
    if (ok !== undefined) notify("success", t("Merged into {base}").replace("{base}", w.base), w.branch, { label: t("Remove Worktree…"), run: () => remove(w, home) });
  };
  return (
    <div className="banner worktree">
      <Icon name="local-branch" />
      <span className="grow ellipsis" title={w.path}>{t("Own worktree")} · <strong>{w.branch}</strong> {t("from")} {w.base || "HEAD"}</span>
      <Button small onClick={() => openProject(home)}>{t("To the Project")}</Button>
      <Button small disabled={busy || !w.base} onClick={() => merge().finally(() => setBusy(false))}>{t("Merge into {base}").replace("{base}", w.base)}</Button>
      <Button small disabled={busy} onClick={() => remove(w, home)}>{t("Remove…")}</Button>
    </div>
  );
}

async function remove(w: Worktree, home: string) {
  if (get().runs.some((r) => r.isRunning && inside(r.directory, w))) {
    return notify("warning", t("A session is still running in this worktree"), t("Stop it first."));
  }
  const git = await attempt(() => api.gitSnapshot(w.path));
  if (!git) return;
  const lost = git.changes.length;
  const ok = await confirmDialog(
    t("Remove the worktree?"),
    (lost ? `${t("{n} uncommitted files are lost for good.").replace("{n}", String(lost))} ` : "") + t("The folder {path} is deleted, including ignored files in it. The branch {branch} stays.").replace("{path}", w.path).replace("{branch}", w.branch),
    { ok: t("Remove"), danger: true },
  );
  if (!ok) return;
  if (inside(get().project?.root ?? "", w)) await openProject(home);
  const done = await attempt(() => api.worktreeRemove(w.path, lost > 0).then(() => true), "Can't remove the worktree");
  if (!done) return;
  set((s) => ({ recent: s.recent.filter((r) => !inside(r, w)) }));
  notify("success", t("Worktree removed"), w.branch);
}
