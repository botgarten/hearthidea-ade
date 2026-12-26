import { useEffect, useState } from "react";
import { api, type Branch } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { Icon, usePopup, cx } from "../../ui";
import { checkout, fetch, gitOp, push, update } from "./gitActions";
import { openProject, showToolWindow } from "../../lib/actions";
import { useWorktrees } from "./worktrees";
import { useT } from "../../lib/i18n";

/** VCS widget in the main toolbar: current branch, and IDEA's branches popup. */
export function BranchWidget() {
  const t = useT();
  const git = useStore((s) => s.git);
  const { open } = usePopup();
  if (!git?.isRepo) return null;
  const show = (e: React.MouseEvent) => {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    open({ x: r.left, y: r.bottom + 4, minWidth: 340, content: (close) => <BranchesPopup close={close} /> });
  };
  return (
    <button className="widget" onClick={show} title={t("Git Branches")}>
      <Icon name="current-branch" />
      <span className="w-text">{git.branch || t("detached HEAD")}</span>
      {(git.ahead > 0 || git.behind > 0) && (
        <span className="small c-accent">{git.behind > 0 && `↓${git.behind}`}{git.ahead > 0 && `↑${git.ahead}`}</span>
      )}
      {git.merging && <span className="chip warning">MERGING</span>}
      <Icon name="chevron-down" className="chev" />
    </button>
  );
}

function BranchesPopup({ close }: { close: () => void }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const git = useStore((s) => s.git);
  const [branches, setBranches] = useState<Branch[]>([]);
  const [q, setQ] = useState("");
  const worktrees = useWorktrees().filter((w) => !q || w.branch.toLowerCase().includes(q.toLowerCase()));
  useEffect(() => {
    api.gitBranches(root).then(setBranches).catch(() => {});
  }, [root]);
  const match = (b: Branch) => !q || b.name.toLowerCase().includes(q.toLowerCase());
  const local = branches.filter((b) => !b.isRemote && match(b));
  const remote = branches.filter((b) => b.isRemote && match(b) && !b.name.endsWith("/HEAD"));
  const act = (f: () => unknown) => () => { close(); f(); };
  const Item = ({ icon, label, shortcut, run }: { icon: Parameters<typeof Icon>[0]["name"]; label: string; shortcut?: string; run: () => unknown }) => (
    <div className="menu-item" onClick={act(run)}>
      <Icon name={icon} />
      <span className="grow">{label}</span>
      {shortcut && <span className="menu-shortcut">{shortcut}</span>}
    </div>
  );
  const BranchRow = ({ b }: { b: Branch }) => (
    <div className={cx("menu-item")} title={b.subject} onClick={act(() => (b.isCurrent ? null : checkout(b.isRemote ? b.name.replace(/^[^/]+\//, "") : b.name)))}>
      <Icon name={b.isCurrent ? "current-branch" : "local-branch"} />
      <span className="grow ellipsis" style={{ fontWeight: b.isCurrent ? 600 : 400 }}>{b.name}</span>
      {b.track && <span className="subtle small">{b.track}</span>}
      {b.upstream && !b.isRemote && <span className="subtle small ellipsis" style={{ maxWidth: 120 }}>{b.upstream}</span>}
    </div>
  );
  return (
    <div style={{ width: 380 }}>
      <div style={{ padding: "2px 8px 6px" }}>
        <div className="search-field">
          <Icon name="search" />
          <input autoFocus placeholder={t("Search branches and actions")} value={q} onChange={(e) => setQ(e.target.value)} />
        </div>
      </div>
      <div style={{ maxHeight: 480, overflow: "auto" }}>
        {!q && (
          <>
            <Item icon="update" label={t("Update Project…")} shortcut="⌘T" run={update} />
            <Item icon="vcs-commit" label={t("Commit…")} shortcut="⌘K" run={() => showToolWindow("commit")} />
            <Item icon="push" label={t("Push…")} shortcut="⇧⌘K" run={push} />
            <Item icon="fetch" label={t("Fetch")} run={fetch} />
            <Item icon="add" label={t("New Branch…")} shortcut="⌥⌘N" run={() => set({ dialog: { kind: "newBranch" } })} />
            {git?.merging && <Item icon="abort" label={t("Abort Merge")} run={() => gitOp({ op: "mergeAbort" })} />}
            <div className="menu-sep" />
          </>
        )}
        {worktrees.length > 0 && <div className="menu-header">{t("Agent Worktrees")}</div>}
        {worktrees.map((w) => (
          <div key={w.path} className="menu-item" title={w.path} onClick={act(() => openProject(w.path))}>
            <Icon name={root.startsWith(w.path) ? "current-branch" : "folder"} /><span className="grow ellipsis">{w.branch}</span><span className="subtle small">{w.base}</span>
          </div>
        ))}
        {local.length > 0 && <div className="menu-header">{t("Local")}</div>}
        {local.map((b) => <BranchRow key={b.name} b={b} />)}
        {remote.length > 0 && <div className="menu-header">{t("Remote")}</div>}
        {remote.slice(0, 40).map((b) => <BranchRow key={b.name} b={b} />)}
      </div>
    </div>
  );
}
