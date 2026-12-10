import { useEffect, useMemo, useState } from "react";
import { api, type AgentKind, type FileChange } from "../../lib/ipc";
import { get, useStore } from "../../lib/store";
import { attempt, notify, openDiff, openFile, refreshGit, showToolWindow } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Check, Empty, Icon, IconButton, Button, cx, fileIcon, useMenu } from "../../ui";
import { useT } from "../../lib/i18n";
import { confirmDialog } from "../../lib/prompt";
import { ignoreChoices } from "./gitignore";

export function vcsClass(c: FileChange): string {
  if (c.conflict) return "vcs-C";
  if (c.code.includes("?")) return "vcs-U";
  if (c.code.includes("A")) return "vcs-A";
  if (c.code.includes("D")) return "vcs-D";
  return "vcs-M";
}

const draftKey = (root: string) => `hearth2:commitMsg:${root}`;

/** Commit tool window (⌘0): changes tree with inclusion checkboxes, message, Commit / Commit and Push. */
export default function CommitView() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const git = useStore((s) => s.git);
  const defaultAgent = useStore((s) => s.prefs.defaultAgent);
  const menu = useMenu();
  const [excluded, setExcluded] = useState<Set<string>>(new Set());
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [selected, setSelected] = useState<string | null>(null);
  const [message, setMessage] = useState(() => localStorage.getItem(draftKey(root)) ?? "");
  const [amend, setAmend] = useState(false);
  const [busy, setBusy] = useState<null | "commit" | "generate">(null);

  useEffect(() => localStorage.setItem(draftKey(root), message), [root, message]);
  useEffect(() => {
    if (amend && !message && git?.recentCommits[0]) setMessage(git.recentCommits[0]);
  }, [amend]);

  const changes = git?.changes ?? [];
  const groups = useMemo(() => [
    { id: "conflicts", label: t("Merge Conflicts"), items: changes.filter((c) => c.conflict) },
    { id: "changes", label: t("Changes"), items: changes.filter((c) => !c.conflict && !c.code.includes("?")) },
    { id: "unversioned", label: t("Unversioned Files"), items: changes.filter((c) => c.code.includes("?")) },
  ].filter((g) => g.items.length), [changes, t]);
  // IDEA excludes unversioned files by default.
  const included = changes.filter((c) => !excluded.has(c.path) && (!c.code.includes("?") || excluded.has(`+${c.path}`)));
  const isIncluded = (c: FileChange) => included.includes(c);
  const toggle = (c: FileChange) =>
    setExcluded((e) => {
      const x = new Set(e);
      if (c.code.includes("?")) x.has(`+${c.path}`) ? x.delete(`+${c.path}`) : x.add(`+${c.path}`);
      else x.has(c.path) ? x.delete(c.path) : x.add(c.path);
      return x;
    });
  const toggleGroup = (items: FileChange[]) => {
    const all = items.every(isIncluded);
    setExcluded((e) => {
      const x = new Set(e);
      for (const c of items) {
        if (c.code.includes("?")) all ? x.delete(`+${c.path}`) : x.add(`+${c.path}`);
        else all ? x.add(c.path) : x.delete(c.path);
      }
      return x;
    });
  };

  const commit = async (push: boolean) => {
    if (!message.trim()) return notify("warning", t("Enter a commit message"));
    if (!included.length && !amend) return notify("warning", t("No changes selected for commit"));
    setBusy("commit");
    const ok = await attempt(async () => {
      await api.gitUnstageAll(root).catch(() => {});
      if (included.length) await api.gitStage(root, included.map((c) => c.path));
      await api.gitOp(root, { op: "commit", message: message.trim(), amend });
      if (push) {
        const g = get().git;
        await api.gitOp(root, { op: "push", branch: g?.branch ?? "", setUpstream: !g?.upstream });
      }
      return true;
    }, push ? "Commit and push failed" : "Commit failed");
    setBusy(null);
    refreshGit();
    if (ok) {
      notify("success", push ? t("Committed and pushed") : t("Committed"), `${included.length} ${t("files")}: ${message.split("\n")[0]}`, {
        label: t("Show in Log"),
        run: () => showToolWindow("git"),
      });
      setMessage("");
      setAmend(false);
      setExcluded(new Set());
    }
  };

  const generate = async () => {
    setBusy("generate");
    const msg = await attempt(() => api.gitGenerateMessage(root, defaultAgent as AgentKind), "Can't generate a commit message");
    setBusy(null);
    if (msg) setMessage(msg.trim());
  };

  const rowMenu = (e: React.MouseEvent, c: FileChange) => {
    setSelected(c.path);
    const untracked = c.code.includes("?");
    menu(e, [
      { label: t("Show Diff"), icon: "diff", shortcut: "⌘D", run: () => openDiff(c.path, false, untracked) },
      { label: t("Jump to Source"), icon: "edit", shortcut: "F4", run: () => openFile(c.path), disabled: c.code.includes("D") },
      { separator: true },
      c.staged
        ? { label: t("Unstage"), icon: "remove", run: () => attempt(() => api.gitUnstage(root, [c.path])).then(refreshGit) }
        : { label: t("Stage"), icon: "add", run: () => attempt(() => api.gitStage(root, [c.path])).then(refreshGit) },
      { label: t("Rollback…"), icon: "rollback", shortcut: "⌥⌘Z", run: () => rollback([c]) },
      ...(untracked
        ? [
            { separator: true },
            {
              label: t("Add to .gitignore"),
              icon: "gitignore" as const,
              children: ignoreChoices(c.path).map((o) => ({
                label: o.pattern,
                shortcut: o.kind === "file" ? t("this file") : o.kind === "folder" ? t("folder") : t("all files with this extension"),
                run: () => ignore(o.pattern),
              })),
            },
          ]
        : []),
    ]);
  };

  const ignore = async (pattern: string) => {
    const file = await attempt(() => api.gitIgnore(root, [pattern]), "Can't update .gitignore");
    if (!file) return;
    refreshGit();
    const rel = file.startsWith(root + "/") ? file.slice(root.length + 1) : null;
    notify("success", t("Added to .gitignore"), pattern, rel ? { label: t("Open .gitignore"), run: () => openFile(rel) } : undefined);
  };

  const rollback = async (items: FileChange[]) => {
    if (!items.length) return;
    const names = items.length === 1 ? items[0].path : `${items.length} ${t("files")}`;
    if (!(await confirmDialog(t("Rollback Changes"), `${t("Rollback changes in")} ${names}?`, { ok: t("Rollback"), danger: true }))) return;
    const untracked = items.filter((c) => c.code.includes("?")).map((c) => c.path);
    const tracked = items.filter((c) => !c.code.includes("?")).map((c) => c.path);
    await attempt(() => api.gitDiscard(root, tracked, untracked), "Rollback failed");
    refreshGit();
  };

  const actions = (
    <>
      <IconButton icon="refresh" title={t("Refresh")} onClick={refreshGit} />
      <IconButton icon="rollback" title={t("Rollback…")} shortcut="⌥⌘Z" disabled={!included.length} onClick={() => rollback(included)} />
      <IconButton icon="diff" title={t("Show Diff")} shortcut="⌘D" disabled={!selected} onClick={() => { const c = changes.find((x) => x.path === selected); if (c) openDiff(c.path, false, c.code.includes("?")); }} />
    </>
  );

  return (
    <ToolWindow id="commit" title={t("Commit")} actions={actions}>
      <div className="col fill">
        <div className="tree fill" role="tree" aria-label={t("Changes")} style={{ overflowX: "hidden" }}>
          {!changes.length && <Empty title={t("No changes")}>{git?.branch && <span className="subtle">{t("Working tree of")} {git.branch} {t("is clean.")}</span>}</Empty>}
          {groups.map((g) => {
            const all = g.items.every(isIncluded);
            const some = g.items.some(isIncluded);
            return (
              <div key={g.id} role="group">
                <div className="tree-row bold" role="treeitem" aria-expanded={!collapsed.has(g.id)} onClick={() => setCollapsed((c) => { const x = new Set(c); x.has(g.id) ? x.delete(g.id) : x.add(g.id); return x; })}>
                  <Icon name={collapsed.has(g.id) ? "chevron-right" : "chevron-down"} size={14} />
                  <Check on={all} mixed={!all && some} onChange={() => toggleGroup(g.items)} />
                  <span className={g.id === "unversioned" ? "vcs-U" : g.id === "conflicts" ? "vcs-C" : undefined}>{g.label}</span>
                  <span className="subtle small">{g.items.length} {t("files")}</span>
                </div>
                {!collapsed.has(g.id) && g.items.map((c) => {
                  const name = c.path.split("/").pop()!;
                  const dir = c.path.slice(0, c.path.length - name.length - 1);
                  return (
                    <div
                      key={c.path}
                      role="treeitem"
                      aria-selected={selected === c.path}
                      className={cx("tree-row", selected === c.path && "selected")}
                      style={{ paddingLeft: 26 }}
                      onClick={() => setSelected(c.path)}
                      onDoubleClick={() => (c.conflict || c.code.includes("D") ? openDiff(c.path, false, false) : openDiff(c.path, false, c.code.includes("?")))}
                      onContextMenu={(e) => rowMenu(e, c)}
                      title={c.path}
                    >
                      <Check on={isIncluded(c)} onChange={() => toggle(c)} />
                      <Icon name={fileIcon(name)} />
                      <span className={cx("label", vcsClass(c))} style={{ minWidth: "3em" }}>{name}</span>
                      {dir && <span className="detail small">{dir}</span>}
                      <span className="grow" />
                      {(c.added > 0 || c.removed > 0) && (
                        <span className="small mono" style={{ flex: "0 1000 auto", minWidth: 0, overflow: "hidden" }}>
                          <span className="vcs-A">+{c.added}</span> <span className="vcs-D">−{c.removed}</span>
                        </span>
                      )}
                    </div>
                  );
                })}
              </div>
            );
          })}
        </div>
        <div className="commit-box">
          <div className="row" style={{ gap: 12, padding: "2px 6px 0 12px" }}>
            <Check on={amend} onChange={setAmend} label={t("Amend")} />
            <span className="grow" />
            <IconButton icon="ai" title={t("Generate Commit Message with the default agent")} disabled={busy !== null || !changes.length} onClick={generate} />
          </div>
          <textarea
            className="commit-msg"
            aria-label={t("Commit Message")}
            placeholder={t("Commit Message")}
            value={message}
            onChange={(e) => setMessage(e.target.value)}
            onKeyDown={(e) => {
              if ((e.metaKey || e.ctrlKey) && e.key === "Enter") { e.preventDefault(); commit(e.altKey || e.shiftKey); }
            }}
            disabled={busy === "generate"}
          />
        </div>
        <div className="commit-bar">
          <Button variant="primary" disabled={busy !== null} onClick={() => commit(false)} title="⌘⏎">
            {busy === "commit" ? t("Committing…") : amend ? t("Amend Commit") : t("Commit")}
          </Button>
          <Button disabled={busy !== null || !git?.branch} onClick={() => commit(true)} title="⌥⌘K">
            {amend ? t("Amend Commit and Push…") : t("Commit and Push…")}
          </Button>
          <span className="grow" />
          <span className="subtle small">{included.length}/{changes.length}</span>
        </div>
      </div>
    </ToolWindow>
  );
}
