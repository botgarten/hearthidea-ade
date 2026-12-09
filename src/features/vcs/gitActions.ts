import { api, type GitOperation } from "../../lib/ipc";
import { get } from "../../lib/store";
import { fail, notify, refreshGit } from "../../lib/actions";
import { t } from "../../lib/i18n";

/** Git console: every command HearthIDEA runs, with its output (IDEA's Git › Console tab). */
export interface ConsoleEntry { time: number; command: string; output: string; ok: boolean }
const entries: ConsoleEntry[] = [];
const subs = new Set<() => void>();
export const gitConsole = {
  entries: () => entries,
  subscribe: (f: () => void) => { subs.add(f); return () => { subs.delete(f); }; },
  clear: () => { entries.length = 0; subs.forEach((f) => f()); },
};
function log(command: string, output: string, ok: boolean) {
  entries.push({ time: Date.now(), command, output, ok });
  if (entries.length > 300) entries.shift();
  subs.forEach((f) => f());
}

function describe(op: GitOperation): string {
  switch (op.op) {
    case "fetch": return "git fetch --all --prune";
    case "fetchUpstream": return "git fetch";
    case "fastForward": return "git merge --ff-only @{u}";
    case "commit": return `git commit${op.amend ? " --amend" : ""} -m "${op.message.split("\n")[0]}"`;
    case "merge": return `git merge ${op.branch}`;
    case "mergeAbort": return "git merge --abort";
    case "stash": return `git stash push${op.includeUntracked ? " -u" : ""} -m "${op.message}"`;
    case "stashApply": return `git stash apply stash@{${op.index}}`;
    case "stashPop": return `git stash pop stash@{${op.index}}`;
    case "stashDrop": return `git stash drop stash@{${op.index}}`;
    case "push": return `git push${op.setUpstream ? " -u origin" : ""} ${op.branch}`;
  }
}

/** Runs a Git command, logs it to the console and reports the result. */
export async function git<T>(command: string, f: (root: string) => Promise<T>, success?: string): Promise<T | undefined> {
  const root = get().project?.root;
  if (!root) return;
  try {
    const out = await f(root);
    log(command, typeof out === "string" ? out : "", true);
    if (success) notify("success", success, typeof out === "string" ? out.split("\n").slice(-3).join("\n") : undefined);
    return out;
  } catch (e) {
    const msg = e instanceof Error ? e.message : String(e);
    log(command, msg, false);
    fail(e, `${command} ${t("failed")}`);
    return undefined;
  } finally {
    refreshGit();
  }
}

export const gitOp = (op: GitOperation, success?: string) => git(describe(op), (root) => api.gitOp(root, op), success);

export const update = () => git("git pull", (root) => api.gitPull(root), t("Project updated"));
export const push = () => {
  const g = get().git;
  return gitOp({ op: "push", branch: g?.branch ?? "", setUpstream: !g?.upstream }, t("Pushed"));
};
export const fetch = () => gitOp({ op: "fetch" }, t("Fetched"));
export const checkout = (name: string) => git(`git checkout ${name}`, (root) => api.gitCheckout(root, name), `${t("Checked out")} ${name}`);
export const createBranch = (name: string) => git(`git checkout -b ${name}`, (root) => api.gitCreateBranch(root, name), `${t("Created")} ${name}`);
