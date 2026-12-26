// Going back to the project's files before an agent's turn (crates/hearth-git/src/checkpoint.rs).
import { useEffect, useState } from "react";
import { api, type Checkpoint } from "../../lib/ipc";
import { get, set, useStore } from "../../lib/store";
import { attempt, notify, openCommitDiff, refreshGit } from "../../lib/actions";
import { confirmDialog } from "../../lib/prompt";
import { Button, Dialog, Empty } from "../../ui";
import { t, useT } from "../../lib/i18n";

export async function showCheckpointDiff(root: string, id: string) {
  const d = await attempt(() => api.checkpointDiff(root, id), "Can't compare with the checkpoint");
  if (d === undefined) return;
  if (!d.trim()) return notify("info", t("Nothing has changed since then."));
  // A new tab each time: the diff is a snapshot of this moment.
  openCommitDiff(`cp-${id}-${Date.now()}`, t("Changes since the message"), d);
}

async function back(root: string, id: string, undo: boolean) {
  const r = await attempt(() => api.checkpointRestore(root, id), "Can't restore the checkpoint");
  if (!r) return;
  refreshGit();
  if (!r.restored && !r.deleted) return notify("info", t("Nothing has changed since then."));
  const what = t("{a} files restored, {b} new files removed").replace("{a}", String(r.restored)).replace("{b}", String(r.deleted));
  notify("success", undo ? t("Undone") : t("Files are back"), what, { label: t("Undo"), run: () => back(root, r.undo, true) });
}

export async function restoreCheckpoint(root: string, id: string) {
  const { runs, dirty, tabs } = get();
  if (runs.some((r) => r.directory === root && r.isRunning && r.kind !== "shell" && r.status === "running")) {
    return notify("warning", t("An agent is still working"), t("Stop it first, otherwise it keeps changing files while they are restored."));
  }
  if (tabs.some((x) => dirty[x.id])) return notify("warning", t("Save your open files first."));
  const ok = await confirmDialog(
    t("Restore the files from before this message?"),
    t("Changed files go back and files created since then are removed, including your own edits. Ignored files, commits and the conversation stay. You can undo this."),
    { ok: t("Restore"), danger: true },
  );
  if (ok) await back(root, id, false);
}

export function CheckpointsDialog() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [list, setList] = useState<Checkpoint[] | null>(null);
  useEffect(() => { attempt(() => api.checkpointList(root)).then((l) => setList(l ?? [])); }, [root]);
  const close = () => set({ dialog: null });
  return (
    <Dialog title={t("Checkpoints")} onClose={close} width={620} footer={<Button onClick={close}>{t("Close")}</Button>}>
      <div className="small subtle">{t("HIDE saves the project's files before each agent turn, outside your repository. Ignored files are not included.")}</div>
      <div className="cp-list">
        {list?.map((c) => (
          <div key={c.id + c.at} className="cp-row">
            <span className="subtle small mono">{new Date(c.at).toLocaleString([], { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" })}</span>
            <span className="grow ellipsis" title={c.title}>{t(c.title)}</span>
            <Button small onClick={() => { close(); showCheckpointDiff(root, c.id); }}>{t("Show Changes")}</Button>
            <Button small onClick={() => { close(); restoreCheckpoint(root, c.id); }}>{t("Restore…")}</Button>
          </div>
        ))}
        {list && !list.length && <Empty title={t("No checkpoints yet")}>{t("The first one is made with the next message to an agent.")}</Empty>}
      </div>
    </Dialog>
  );
}
