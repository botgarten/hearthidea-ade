import { useMemo, useState } from "react";
import type { TextHit, Usage } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { openFile } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton, cx, fileIcon } from "../../ui";
import { useT } from "../../lib/i18n";

type Hit = (TextHit | Usage) & { kind?: Usage["kind"]; container?: string | null };

function Preview({ h }: { h: Hit }) {
  const text = h.preview;
  const start = Math.max(0, h.column);
  const lead = text.length - text.trimStart().length;
  return (
    <span className="hit-preview grow">
      {text.slice(lead, start)}
      <mark>{text.slice(start, start + h.length)}</mark>
      {text.slice(start + h.length)}
    </span>
  );
}

const KIND_LABEL: Record<Usage["kind"], string> = { definition: "Declaration", code: "Usages in code", importLine: "Import", comment: "Usages in comments" };

/** Find tool window (⌘3): one content tab per Find Usages / Find in Files search. */
export default function FindView() {
  const t = useT();
  const results = useStore((s) => s.find);
  const activeId = useStore((s) => s.activeFind);
  const current = results.find((r) => r.id === activeId) ?? results[results.length - 1];
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [sel, setSel] = useState<string | null>(null);
  const [groupByKind, setGroupByKind] = useState(true);

  const hits: Hit[] = current?.kind === "usages" ? current.usages?.usages ?? [] : current?.hits ?? [];
  const groups = useMemo(() => {
    const m = new Map<string, Map<string, Hit[]>>();
    for (const h of hits) {
      const g = current?.kind === "usages" && groupByKind ? t(KIND_LABEL[h.kind ?? "code"]) : "";
      if (!m.has(g)) m.set(g, new Map());
      const files = m.get(g)!;
      if (!files.has(h.path)) files.set(h.path, []);
      files.get(h.path)!.push(h);
    }
    return [...m.entries()];
  }, [hits, current, groupByKind, t]);
  const flat = groups.flatMap(([, files]) => [...files.values()].flat());
  const toggle = (k: string) => setCollapsed((c) => { const x = new Set(c); x.has(k) ? x.delete(k) : x.add(k); return x; });
  const go = (d: number) => {
    const i = flat.findIndex((h) => `${h.path}:${h.line}:${h.column}` === sel);
    const h = flat[Math.max(0, Math.min(flat.length - 1, i + d))];
    if (h) { setSel(`${h.path}:${h.line}:${h.column}`); openFile(h.path, h.line, h.column, h.length); }
  };
  const close = (id: string) => set((s) => ({ find: s.find.filter((f) => f.id !== id), activeFind: s.activeFind === id ? null : s.activeFind }));

  const actions = (
    <>
      <IconButton icon="chevron-up" title={t("Previous Occurrence")} shortcut="⌥⌘↑" disabled={!flat.length} onClick={() => go(-1)} />
      <IconButton icon="chevron-down" title={t("Next Occurrence")} shortcut="⌥⌘↓" disabled={!flat.length} onClick={() => go(1)} />
      {current?.kind === "usages" && <IconButton icon="structure" title={t("Group by Usage Type")} pressed={groupByKind} onClick={() => setGroupByKind(!groupByKind)} />}
      <IconButton icon="expand-all" title={t("Expand All")} onClick={() => setCollapsed(new Set())} />
      <IconButton icon="collapse-all" title={t("Collapse All")} onClick={() => setCollapsed(new Set(groups.flatMap(([g, f]) => [...f.keys()].map((p) => g + p))))} />
    </>
  );
  return (
    <ToolWindow
      id="find"
      title={t("Find")}
      actions={actions}
      tabs={results.length ? { items: results.map((r) => ({ id: r.id, label: r.title, closable: true })), value: current?.id ?? null, onChange: (id) => set({ activeFind: id }), onClose: close } : undefined}
    >
      {!current ? (
        <Empty title={t("No search results")}>
          <span className="subtle">{t("Find Usages with ⌥F7, Find in Files with ⇧⌘F.")}</span>
        </Empty>
      ) : current.usages === undefined && current.hits === undefined ? (
        <Empty title={t("Searching…")} />
      ) : !hits.length ? (
        <Empty title={t("Nothing found")} />
      ) : (
        <div className="tree" role="tree">
          <div className="tree-row subtle small" style={{ paddingLeft: 6 }}>
            {hits.length} {t("results in")} {new Set(hits.map((h) => h.path)).size} {t("files")}
            {current.usages?.truncated && ` · ${t("truncated")}`}
          </div>
          {groups.map(([g, files]) => (
            <div key={g} role="group">
              {g && (
                <div className="tree-row bold" onClick={() => toggle(`#${g}`)} role="treeitem" aria-expanded={!collapsed.has(`#${g}`)}>
                  <Icon name={collapsed.has(`#${g}`) ? "chevron-right" : "chevron-down"} size={14} />
                  <span>{g}</span>
                  <span className="subtle small">{[...files.values()].flat().length}</span>
                </div>
              )}
              {!collapsed.has(`#${g}`) && [...files.entries()].map(([path, list]) => {
                const key = g + path;
                return (
                  <div key={path} role="group">
                    <div className="tree-row" style={{ paddingLeft: g ? 22 : 4 }} onClick={() => toggle(key)} role="treeitem" aria-expanded={!collapsed.has(key)}>
                      <Icon name={collapsed.has(key) ? "chevron-right" : "chevron-down"} size={14} />
                      <Icon name={fileIcon(path)} />
                      <span>{path.split("/").pop()}</span>
                      <span className="subtle small ellipsis">{path.split("/").slice(0, -1).join("/")}</span>
                      <span className="subtle small">{list.length}</span>
                    </div>
                    {!collapsed.has(key) && list.map((h) => {
                      const k = `${h.path}:${h.line}:${h.column}`;
                      return (
                        <div
                          key={k}
                          role="treeitem"
                          aria-selected={sel === k}
                          className={cx("tree-row", sel === k && "selected")}
                          style={{ paddingLeft: g ? 58 : 40 }}
                          onClick={() => setSel(k)}
                          onDoubleClick={() => openFile(h.path, h.line, h.column, h.length)}
                          title={h.container ?? undefined}
                        >
                          <span className="subtle small mono" style={{ minWidth: 36, textAlign: "right" }}>{h.line}</span>
                          <Preview h={h} />
                        </div>
                      );
                    })}
                  </div>
                );
              })}
            </div>
          ))}
        </div>
      )}
    </ToolWindow>
  );
}
