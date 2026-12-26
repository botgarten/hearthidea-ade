import { useEffect, useMemo, useRef, useState } from "react";
import { api, type SearchItem, type TextHit } from "../../lib/ipc";
import { get, set, setPrefs, useStore } from "../../lib/store";
import { chooseProject, openFile, showToolWindow, toggleView } from "../../lib/actions";
import { Icon, cx, fileIcon, type IconName } from "../../ui";
import { TOOL_WINDOWS } from "../../workbench/registry";
import { fetch, push, update } from "../vcs/gitActions";
import { openWhatsNew } from "../whatsnew/whatsNew";
import { score } from "./fuzzy";
import { runEditorCommand } from "../editor/editorCommands";
import { useT, t as tr } from "../../lib/i18n";

type Scope = "all" | "files" | "symbols" | "actions" | "text";
interface Action { title: string; icon?: IconName; shortcut?: string; run: () => void }

function actions(): Action[] {
  return [
    ...TOOL_WINDOWS.map((w) => ({ title: `${tr(w.title)} ${tr("Tool Window")}`, icon: w.icon, shortcut: w.shortcut, run: () => showToolWindow(w.id) })),
    { title: tr("New Agent Session…"), icon: "add", shortcut: "⌃⇧A", run: () => set({ dialog: { kind: "startAgent" } }) },
    { title: tr("Open Project…"), icon: "folder", shortcut: "⌘O", run: chooseProject },
    { title: tr("Settings…"), icon: "settings", shortcut: "⌘,", run: () => set({ settingsOpen: "appearance" }) },
    { title: tr("Sandbox Settings…"), icon: "locked", run: () => set({ settingsOpen: "sandbox" }) },
    { title: tr("Switch between Agents and Classic View"), icon: "layout", shortcut: "⌥⌘A", run: toggleView },
    { title: tr("What's New…"), icon: "info", run: () => openWhatsNew() },
    { title: tr("Commit…"), icon: "vcs-commit", shortcut: "⌘K", run: () => showToolWindow("commit") },
    { title: tr("Update Project…"), icon: "update", shortcut: "⌘T", run: update },
    { title: tr("Push…"), icon: "push", shortcut: "⇧⌘K", run: push },
    { title: tr("Fetch"), icon: "fetch", run: fetch },
    { title: tr("Rename Symbol…"), icon: "edit", shortcut: "⇧F6", run: () => runEditorCommand("rename") },
    { title: tr("Reformat File"), icon: "edit", shortcut: "⌥⌘L", run: () => runEditorCommand("format") },
    { title: tr("Annotate with Git Blame"), icon: "history", run: () => runEditorCommand("blame") },
    { title: tr("Checkpoints…"), icon: "rollback", run: () => set({ dialog: { kind: "checkpoints" } }) },
    { title: tr("New Branch…"), icon: "add", run: () => set({ dialog: { kind: "newBranch" } }) },
    { title: tr("Find in Files…"), icon: "find", shortcut: "⇧⌘F", run: () => set({ dialog: { kind: "findInFiles" } }) },
    { title: tr("New Spec…"), icon: "documentation", run: () => set({ dialog: { kind: "newSpec" } }) },
    { title: tr("Switch to Light Theme"), icon: "layout", run: () => setPrefs({ theme: "light" }) },
    { title: tr("Switch to Dark Theme"), icon: "layout", run: () => setPrefs({ theme: "dark" }) },
    { title: tr("Compact Mode"), icon: "layout", run: () => setPrefs({ compact: !get().prefs.compact }) },
    { title: tr("Toggle Auto-Save"), icon: "green-check", run: () => setPrefs({ autoSave: !get().prefs.autoSave }) },
  ];
}

interface Row { key: string; group: string; title: string; subtitle?: string; icon: IconName; shortcut?: string; run: () => void }

/** Search Everywhere (double ⇧): All, Files, Symbols, Actions and Text tabs as in IDEA. */
export function SearchEverywhere({ initial }: { initial: Scope }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const recentFiles = useStore((s) => s.tabs.filter((x) => x.kind === "file").map((x) => (x.kind === "file" ? x.path : "")).reverse());
  const [scope, setScope] = useState<Scope>(initial);
  const [q, setQ] = useState("");
  const [items, setItems] = useState<SearchItem[]>([]);
  const [hits, setHits] = useState<TextHit[]>([]);
  const [active, setActive] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);
  const close = () => set({ searchOpen: null });

  useEffect(() => {
    let alive = true;
    const h = setTimeout(async () => {
      if (scope === "text") {
        if (q.length < 2) return setHits([]);
        const r = await api.searchText(root, { text: q, caseSensitive: false, wholeWords: false, regex: false }).catch(() => []);
        if (alive) setHits(r.slice(0, 200));
      } else if (scope !== "actions" && q) {
        const r = await api.searchEverywhere(root, q, scope === "all" ? "all" : scope).catch(() => []);
        if (alive) setItems(r);
      } else setItems([]);
    }, scope === "text" ? 220 : 60);
    return () => { alive = false; clearTimeout(h); };
  }, [q, scope, root]);
  useEffect(() => setActive(0), [q, scope]);

  const rows: Row[] = useMemo(() => {
    const out: Row[] = [];
    if (scope === "text") {
      for (const h of hits) out.push({ key: `${h.path}:${h.line}:${h.column}`, group: "", title: h.preview.trim(), subtitle: `${h.path}:${h.line}`, icon: fileIcon(h.path), run: () => openFile(h.path, h.line, h.column, h.length) });
      return out;
    }
    if (!q && (scope === "all" || scope === "files")) {
      for (const p of recentFiles.slice(0, 12)) out.push({ key: `r:${p}`, group: t("Recent Files"), title: p.split("/").pop()!, subtitle: p, icon: fileIcon(p), run: () => openFile(p) });
    }
    if (scope === "all" || scope === "actions") {
      const acts = actions()
        .map((a) => ({ a, s: q ? score(q, a.title) : 0 }))
        .filter((x) => !q || x.s > 0)
        .sort((a, b) => b.s - a.s)
        .slice(0, scope === "all" ? 5 : 50);
      if (q || scope === "actions") for (const { a } of acts) out.push({ key: `a:${a.title}`, group: t("Actions"), title: a.title, icon: a.icon ?? "run-anything", shortcut: a.shortcut, run: a.run });
    }
    for (const it of items) {
      out.push({
        key: `${it.scope}:${it.path}:${it.line ?? 0}:${it.title}`,
        group: it.scope === "symbols" ? t("Symbols") : t("Files"),
        title: it.title,
        subtitle: it.subtitle,
        icon: it.scope === "symbols" ? ((["class", "interface", "enum", "method", "function", "field", "variable", "type"].includes(it.kind ?? "") ? it.kind : "class") as IconName) : fileIcon(it.title),
        run: () => openFile(it.path, it.line ?? undefined),
      });
    }
    // All: actions first only if they match best; IDEA groups by contributor.
    return scope === "all" ? [...out.filter((r) => r.group !== t("Actions")), ...out.filter((r) => r.group === t("Actions"))] : out;
  }, [items, hits, q, scope, recentFiles, t]);

  const pick = (r: Row) => { close(); r.run(); };
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") { e.preventDefault(); close(); }
    else if (e.key === "ArrowDown") { e.preventDefault(); setActive((a) => Math.min(rows.length - 1, a + 1)); }
    else if (e.key === "ArrowUp") { e.preventDefault(); setActive((a) => Math.max(0, a - 1)); }
    else if (e.key === "Enter" && rows[active]) { e.preventDefault(); pick(rows[active]); }
    else if (e.key === "Tab") {
      e.preventDefault();
      const order: Scope[] = ["all", "files", "symbols", "actions", "text"];
      setScope(order[(order.indexOf(scope) + (e.shiftKey ? 4 : 1)) % 5]);
    }
  };
  useEffect(() => {
    listRef.current?.querySelector(".se-row.active")?.scrollIntoView({ block: "nearest" });
  }, [active]);
  const tabs: { id: Scope; label: string }[] = [
    { id: "all", label: t("All") }, { id: "files", label: t("Files") }, { id: "symbols", label: t("Symbols") }, { id: "actions", label: t("Actions") }, { id: "text", label: t("Text") },
  ];
  let lastGroup = "";
  return (
    <>
      <div className="modal-layer" style={{ background: "transparent" }} onMouseDown={close} />
      <div className="se" role="dialog" aria-label={t("Search Everywhere")} onKeyDown={onKey}>
        <div className="se-tabs" role="tablist">
          {tabs.map((x) => (
            <button key={x.id} role="tab" aria-selected={scope === x.id} className={cx("tab", scope === x.id && "selected")} onClick={() => setScope(x.id)}>
              <span className="tab-label">{x.label}</span>
            </button>
          ))}
          <span className="grow" />
          <span className="subtle small" style={{ paddingRight: 8 }}>Tab ⇥</span>
        </div>
        <div className="se-input">
          <Icon name="search" />
          <input autoFocus value={q} onChange={(e) => setQ(e.target.value)} placeholder={{ all: t("Search files, symbols and actions"), files: t("Search files"), symbols: t("Search classes, methods and fields"), actions: t("Search actions"), text: t("Text in files") }[scope]} spellCheck={false} />
        </div>
        <div className="se-list" ref={listRef} role="listbox">
          {rows.map((r, i) => {
            const header = r.group && r.group !== lastGroup;
            lastGroup = r.group;
            return (
              <div key={r.key}>
                {header && <div className="se-group">{r.group}</div>}
                <div role="option" aria-selected={i === active} className={cx("se-row", i === active && "active")} onMouseMove={() => i !== active && setActive(i)} onClick={() => pick(r)}>
                  <Icon name={r.icon} />
                  <span className="t">{r.title}</span>
                  {r.subtitle && <span className="s">{r.subtitle}</span>}
                  {r.shortcut && <span className="s">{r.shortcut}</span>}
                </div>
              </div>
            );
          })}
          {!rows.length && q && <div className="se-group" style={{ padding: 14 }}>{t("Nothing found")}</div>}
        </div>
      </div>
    </>
  );
}
