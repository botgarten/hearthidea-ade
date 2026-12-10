import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, type FsEntry } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { attempt, openFile, previewFile, sendToAgent } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Icon, IconButton, cx, fileIcon, useMenu } from "../../ui";
import { confirmDialog, inputDialog } from "../../lib/prompt";
import { useT } from "../../lib/i18n";

const expandedKey = (root: string) => `hearth2:expanded:${root}`;

interface Row { entry: FsEntry; depth: number }

/** Project tool window (⌘1): lazily loaded file tree with VCS colours, as IDEA's Project view. */
export default function ProjectView() {
  const t = useT();
  const project = useStore((s) => s.project)!;
  const root = project.root;
  const fsTick = useStore((s) => s.fsTick);
  const changes = useStore((s) => s.git?.changes);
  const activeTab = useStore((s) => s.tabs.find((x) => x.id === s.activeTab));
  const [children, setChildren] = useState<Record<string, FsEntry[]>>({});
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set(JSON.parse(localStorage.getItem(expandedKey(root)) ?? "[]")));
  const [sel, setSel] = useState<string | null>(null);
  const [showExcluded, setShowExcluded] = useState(true);
  const treeRef = useRef<HTMLDivElement>(null);
  const menu = useMenu();

  const load = useCallback(async (dir: string) => {
    const list = await api.list(root, dir).catch(() => [] as FsEntry[]);
    setChildren((c) => ({ ...c, [dir]: list }));
  }, [root]);

  useEffect(() => {
    load("");
    expanded.forEach((d) => load(d));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [root, fsTick]);
  useEffect(() => localStorage.setItem(expandedKey(root), JSON.stringify([...expanded])), [root, expanded]);

  const status = useMemo(() => {
    const m = new Map<string, string>();
    for (const c of changes ?? []) {
      const cls = c.conflict ? "vcs-C" : c.code.includes("?") ? "vcs-U" : c.code.includes("A") ? "vcs-A" : c.code.includes("D") ? "vcs-D" : "vcs-M";
      m.set(c.path, cls);
      // Parent directories of changed files are shown as modified, like IDEA.
      const parts = c.path.split("/");
      for (let i = 1; i < parts.length; i++) {
        const d = parts.slice(0, i).join("/");
        if (!m.has(d)) m.set(d, "vcs-M");
      }
    }
    return m;
  }, [changes]);

  const rows: Row[] = useMemo(() => {
    const out: Row[] = [];
    const walk = (dir: string, depth: number) => {
      for (const e of children[dir] ?? []) {
        if (e.excluded && !showExcluded) continue;
        out.push({ entry: e, depth });
        if (e.dir && expanded.has(e.path)) walk(e.path, depth + 1);
      }
    };
    walk("", 1);
    return out;
  }, [children, expanded, showExcluded]);

  const toggle = (e: FsEntry) => {
    setExpanded((x) => {
      const n = new Set(x);
      if (n.has(e.path)) n.delete(e.path);
      else {
        n.add(e.path);
        load(e.path);
      }
      return n;
    });
  };
  const activate = (e: FsEntry) => (e.dir ? toggle(e) : openFile(e.path));

  /** Select Opened File (⌥F1 in IDEA): expand the parents of the active editor's file. */
  const locate = async () => {
    if (activeTab?.kind !== "file") return;
    const parts = activeTab.path.split("/");
    const dirs = parts.slice(0, -1).map((_, i) => parts.slice(0, i + 1).join("/"));
    await Promise.all(dirs.map(load));
    setExpanded((x) => new Set([...x, ...dirs]));
    setSel(activeTab.path);
    requestAnimationFrame(() => treeRef.current?.querySelector(".tree-row.selected")?.scrollIntoView({ block: "nearest" }));
  };

  const dirOf = (e?: FsEntry) => (!e ? "" : e.dir ? e.path : e.path.split("/").slice(0, -1).join("/"));
  const create = async (base: string, dir: boolean) => {
    const name = await inputDialog(dir ? t("New Directory") : t("New File"), { label: dir ? t("Name") : t("File name (subfolders with /)"), ok: t("Create") });
    if (!name) return;
    const path = base ? `${base}/${name}` : name;
    const ok = await attempt(() => api.create(root, path, dir), "Can't create");
    if (ok === undefined) return;
    if (base) setExpanded((x) => new Set([...x, base]));
    load(base);
    if (!dir) openFile(path);
  };
  const rename = async (e: FsEntry) => {
    const dot = e.name.lastIndexOf(".");
    const name = await inputDialog(t("Rename"), { label: t("New name"), value: e.name, ok: t("Refactor"), select: [0, dot > 0 && !e.dir ? dot : e.name.length] });
    if (!name || name === e.name) return;
    const to = [...e.path.split("/").slice(0, -1), name].join("/");
    await attempt(() => api.rename(root, e.path, to), "Can't rename");
    set((s) => ({ tabs: s.tabs.map((x) => (x.kind === "file" && x.path === e.path ? { ...x, id: `file:${to}`, path: to, title: name } : x)), activeTab: s.activeTab === `file:${e.path}` ? `file:${to}` : s.activeTab }));
    load(dirOf({ ...e, dir: false }));
  };
  const remove = async (e: FsEntry) => {
    if (!(await confirmDialog(t("Delete"), `${t("Move")} “${e.path}” ${t("to the Trash?")}`, { ok: t("Delete"), danger: true }))) return;
    await attempt(() => api.trash(root, [e.path]), "Can't delete");
    set((s) => ({ tabs: s.tabs.filter((x) => !(x.kind === "file" && (x.path === e.path || x.path.startsWith(e.path + "/")))) }));
    load(dirOf({ ...e, dir: false }));
  };

  const ctx = (ev: React.MouseEvent, e?: FsEntry) => {
    if (e) setSel(e.path);
    const base = dirOf(e);
    menu(ev, [
      { header: t("New") },
      { label: t("File"), icon: "new-file", run: () => create(base, false) },
      { label: t("Directory"), icon: "folder", run: () => create(base, true) },
      { separator: true },
      ...(e
        ? [
            { label: t("Copy Path"), icon: "copy" as const, shortcut: "⇧⌘C", run: () => navigator.clipboard.writeText(`${root}/${e.path}`) },
            { label: t("Copy Relative Path"), shortcut: "⌥⇧⌘C", run: () => navigator.clipboard.writeText(e.path) },
            { separator: true },
            { label: t("Rename…"), icon: "edit" as const, shortcut: "⇧F6", run: () => rename(e) },
            { label: t("Delete…"), icon: "delete" as const, shortcut: "⌫", run: () => remove(e) },
            { separator: true },
            { label: t("Find in Files…"), icon: "find" as const, shortcut: "⇧⌘F", run: () => set({ dialog: { kind: "findInFiles", data: { mask: e.dir ? `${e.path}/**` : e.path } } }) },
            { label: t("Ask Agent about this"), icon: "ai" as const, run: () => sendToAgent(`@${e.path} `) },
            { label: t("Reveal in Finder"), icon: "external-link" as const, run: () => api.reveal(root, e.path) },
          ]
        : [{ label: t("Reveal in Finder"), icon: "external-link" as const, run: () => api.reveal(root, "") }]),
    ]);
  };

  const onKey = (ev: React.KeyboardEvent) => {
    const i = rows.findIndex((r) => r.entry.path === sel);
    const cur = rows[i]?.entry;
    const go = (j: number) => {
      const r = rows[Math.max(0, Math.min(rows.length - 1, j))];
      if (r) {
        setSel(r.entry.path);
        requestAnimationFrame(() => treeRef.current?.querySelector(".tree-row.selected")?.scrollIntoView({ block: "nearest" }));
      }
    };
    if (ev.key === "ArrowDown") { ev.preventDefault(); go(i + 1); }
    else if (ev.key === "ArrowUp") { ev.preventDefault(); go(i - 1); }
    else if (ev.key === "ArrowRight" && cur?.dir) { ev.preventDefault(); if (!expanded.has(cur.path)) toggle(cur); else go(i + 1); }
    else if (ev.key === "ArrowLeft" && cur) {
      ev.preventDefault();
      if (cur.dir && expanded.has(cur.path)) toggle(cur);
      else { const parent = cur.path.split("/").slice(0, -1).join("/"); if (parent) setSel(parent); }
    } else if (ev.key === "Enter" && cur) { ev.preventDefault(); activate(cur); }
    else if (ev.key === "F4" && cur && !cur.dir) { ev.preventDefault(); openFile(cur.path); }
    else if (ev.key === "F6" && ev.shiftKey && cur) { ev.preventDefault(); rename(cur); }
    else if ((ev.key === "Backspace" || ev.key === "Delete") && cur) { ev.preventDefault(); remove(cur); }
  };

  const actions = (
    <>
      <IconButton icon="locate" title={t("Select Opened File")} shortcut="⌥F1" disabled={activeTab?.kind !== "file"} onClick={locate} />
      <IconButton icon="expand-all" title={t("Expand Selected")} onClick={() => { const e = rows.find((r) => r.entry.path === sel)?.entry; if (e?.dir && !expanded.has(e.path)) toggle(e); }} />
      <IconButton icon="collapse-all" title={t("Collapse All")} shortcut="⌘−" onClick={() => setExpanded(new Set())} />
      <IconButton icon={showExcluded ? "show" : "hide"} title={t("Show Excluded Files")} pressed={showExcluded} onClick={() => setShowExcluded(!showExcluded)} />
    </>
  );

  return (
    <ToolWindow id="project" title={t("Project")} actions={actions}>
      <div ref={treeRef} className="tree" role="tree" aria-label={t("Project")} tabIndex={0} onKeyDown={onKey} onContextMenu={(e) => e.target === e.currentTarget && ctx(e)}>
        <div className="tree-row bold" style={{ paddingLeft: 4 }} onContextMenu={(e) => ctx(e)} role="treeitem" aria-expanded>
          <Icon name="chevron-down" size={14} />
          <Icon name="folder" />
          <span>{project.name}</span>
          <span className="subtle small ellipsis">{root.replace(/^\/Users\/[^/]+/, "~")}</span>
        </div>
        {rows.map(({ entry: e, depth }) => {
          const open = expanded.has(e.path);
          const vcs = status.get(e.path);
          return (
            <div
              key={e.path}
              role="treeitem"
              aria-level={depth + 1}
              aria-expanded={e.dir ? open : undefined}
              aria-selected={sel === e.path}
              className={cx("tree-row", sel === e.path && "selected", e.excluded && "excluded", vcs)}
              style={{ paddingLeft: 4 + depth * 18 }}
              title={e.path}
              onClick={() => { setSel(e.path); if (!e.dir) previewFile(e.path); }}
              onDoubleClick={() => activate(e)}
              onContextMenu={(ev) => ctx(ev, e)}
            >
              {e.dir ? (
                <span onClick={(ev) => { ev.stopPropagation(); toggle(e); }} style={{ display: "inline-flex" }}>
                  <Icon name={open ? "chevron-down" : "chevron-right"} size={14} />
                </span>
              ) : (
                <span style={{ width: 14, flex: "none" }} />
              )}
              <Icon name={e.dir ? (e.excluded ? "folder-excluded" : /^(test|tests|__tests__|spec)$/.test(e.name) ? "folder-test" : e.name === "src" ? "folder-source" : "folder") : fileIcon(e.name)} />
              <span className="label ellipsis">{e.name}</span>
              {e.symlink && <Icon name="symlink" size={12} />}
            </div>
          );
        })}
      </div>
    </ToolWindow>
  );
}
