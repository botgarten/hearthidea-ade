import { useEffect, useMemo, useState } from "react";
import { api, type AgentKind, type FileChange } from "../../lib/ipc";
import { get, useStore } from "../../lib/store";
import { attempt, notify, openDiff, openFile, openMerge, refreshGit, showToolWindow } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Check, Empty, Icon, IconButton, Button, cx, fileIcon, useMenu } from "../../ui";
import { useT } from "../../lib/i18n";
import { confirmDialog } from "../../lib/prompt";
import { kbd } from "../../lib/platform";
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
  // Selected rows (⌘-click adds, ⇧-click selects a range); context menu actions apply to all of them.
  const [selection, setSelection] = useState<string[]>([]);
  const [anchor, setAnchor] = useState<string | null>(null);
  const [message, setMessage] = useState(() => localStorage.getItem(draftKey(root)) ?? "");
  const [amend, setAmend] = useState(false);
  const [busy, setBusy] = useState<null | "commit" | "generate">(null);

  useEffect(() => localStorage.setItem(draftKey(root), message), [root, message]);
  useEffect(() => {
    if (amend && !message && git?.recentCommits[0]) setMessage(git.recentCommits[0]);
  }, [amend]);

  useEffect(() => {
    if (git?.merging && git.mergeMessage) setMessage((m) => m || git.mergeMessage!);
  }, [git?.merging, git?.mergeMessage]);

  const changes = git?.changes ?? [];
  const groups = useMemo(() => [
    { id: "conflicts", label: t("Merge Conflicts"), items: changes.filter((c) => c.conflict) },
    { id: "changes", label: t("Changes"), items: changes.filter((c) => !c.conflict && !c.code.includes("?")) },
    { id: "unversioned", label: t("Unversioned Files"), items: changes.filter((c) => c.code.includes("?")) },
  ].filter((g) => g.items.length), [changes, t]);
  const order = groups.flatMap((g) => (collapsed.has(g.id) ? [] : g.items.map((c) => c.path)));
  const selected = changes.filter((c) => selection.includes(c.path));
  const select = (e: React.MouseEvent, c: FileChange) => {
    if (e.shiftKey && anchor && order.includes(anchor)) {
      const [a, b] = [order.indexOf(anchor), order.indexOf(c.path)].sort((x, y) => x - y);
      setSelection(order.slice(a, b + 1));
      return;
    }
    setAnchor(c.path);
    if (e.metaKey || e.ctrlKey) setSelection((s) => (s.includes(c.path) ? s.filter((p) => p !== c.path) : [...s, c.path]));
    else setSelection([c.path]);
  };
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
    if (changes.some((c) => c.conflict)) return notify("warning", t("Resolve the merge conflicts first"), changes.filter((c) => c.conflict).map((c) => c.path).join(", "));
    if (!included.length && !amend && !git?.merging) return notify("warning", t("No changes selected for commit"));
    setBusy("commit");
    const ok = await attempt(async () => {
      // A merge commit takes the whole merge: Git has already staged the other branch's files.
      if (!git?.merging) await api.gitUnstageAll(root).catch(() => {});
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

  const stage = async (items: FileChange[], on: boolean) => {
    const paths = items.map((c) => c.path);
    await attempt(() => (on ? api.gitStage(root, paths) : api.gitUnstage(root, paths)), on ? "Can't stage" : "Can't unstage");
    refreshGit();
  };

  const rowMenu = (e: React.MouseEvent, c: FileChange) => {
    const items = selection.includes(c.path) ? selected : [c];
    if (!selection.includes(c.path)) { setSelection([c.path]); setAnchor(c.path); }
    const one = items.length === 1;
    const untracked = one && c.code.includes("?");
    const count = one ? "" : ` (${items.length})`;
    const toStage = items.filter((x) => !x.conflict && (x.code.includes("?") || x.unstaged));
    const toUnstage = items.filter((x) => x.staged);
    menu(e, [
      ...(one && c.conflict ? [{ label: t("Resolve Conflict…"), icon: "merge" as const, run: () => openMerge(c.path) }] : []),
      { label: t("Show Diff"), icon: "diff", shortcut: "⌘D", run: () => openDiff(c.path, false, c.code.includes("?")), disabled: !one },
      { label: t("Jump to Source"), icon: "edit", shortcut: "F4", run: () => openFile(c.path), disabled: !one || c.code.includes("D") },
      { separator: true },
      ...(toStage.length ? [{ label: t("Stage") + (toStage.length > 1 ? ` (${toStage.length})` : ""), icon: "add" as const, run: () => stage(toStage, true) }] : []),
      ...(toUnstage.length ? [{ label: t("Unstage") + (toUnstage.length > 1 ? ` (${toUnstage.length})` : ""), icon: "remove" as const, run: () => stage(toUnstage, false) }] : []),
      { label: t("Rollback…") + count, icon: "rollback", shortcut: "⌥⌘Z", run: () => rollback(items) },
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
      <IconButton icon="diff" title={t("Show Diff")} shortcut="⌘D" disabled={selected.length !== 1} onClick={() => { const c = selected[0]; if (c) openDiff(c.path, false, c.code.includes("?")); }} />
    </>
  );

  return (
    <ToolWindow id="commit" title={t("Commit")} actions={actions}>
      <div className="col fill">
        <div
          className="tree fill"
          role="tree"
          aria-label={t("Changes")}
          aria-multiselectable
          tabIndex={0}
          style={{ overflowX: "hidden" }}
          onKeyDown={(e) => {
            if ((e.metaKey || e.ctrlKey) && e.key === "a") { e.preventDefault(); setSelection(order); }
            else if (e.key === "Escape") setSelection([]);
            else if (e.key === " " && selected.length) {
              e.preventDefault();
              const on = !selected.every(isIncluded);
              selected.forEach((c) => isIncluded(c) !== on && toggle(c));
            }
          }}
        >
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
                      aria-selected={selection.includes(c.path)}
                      className={cx("tree-row", selection.includes(c.path) && "selected")}
                      style={{ paddingLeft: 26 }}
                      onMouseDown={(e) => e.shiftKey && e.preventDefault()}
                      onClick={(e) => select(e, c)}
                      onDoubleClick={() => (c.conflict ? openMerge(c.path) : c.code.includes("D") ? openDiff(c.path, false, false) : openDiff(c.path, false, c.code.includes("?")))}
                      onContextMenu={(e) => rowMenu(e, c)}
                      title={c.path}
                    >
                      <Check on={isIncluded(c)} onChange={() => toggle(c)} />
                      <Icon name={fileIcon(name)} />
                      <span className={cx("label", vcsClass(c))}>{name}</span>
                      {dir && <span className="detail small">{dir}</span>}
                      <span className="grow" />
                      {(c.added > 0 || c.removed > 0) && (
                        <span className="small mono commit-stat">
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
        {git?.merging && (
          <div className="banner">
            <Icon name="merge" />
            <span className="grow">{changes.some((c) => c.conflict) ? t("Merge in progress: double-click a file to resolve its conflicts.") : t("Merge in progress: commit to finish it.")}</span>
          </div>
        )}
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
          <Button variant="primary" disabled={busy !== null} onClick={() => commit(false)} title={kbd("⌘⏎")}>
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
