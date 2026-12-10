import { useEffect, useState } from "react";
import { api } from "../../lib/ipc";
import { useStore } from "../../lib/store";
import { openFile } from "../../lib/actions";
import { confirmDialog, inputDialog } from "../../lib/prompt";
import { Check, Empty, Icon, IconButton, cx, fileIcon } from "../../ui";
import { useT, t as tr } from "../../lib/i18n";
import { removeAllBreakpoints, removeBreakpoint, setAllEnabled, setCondition, setEnabled, useDebug, type Breakpoint } from "./debugState";

const editCondition = async (path: string, b: Breakpoint) => {
  const c = await inputDialog(`${tr("Breakpoint Condition")} – ${path.split("/").pop()}:${b.line}`, {
    label: tr("Suspend only when this Java expression is true (empty = always)"), value: b.condition ?? "", ok: tr("Done"),
  });
  if (c !== null) setCondition(path, b.line, c);
};

/** Debug › Breakpoints: every breakpoint of the project by file – enable, condition, go to, remove. */
export function BreakpointsPanel() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const all = useDebug((s) => s.breakpoints);
  const verified = useDebug((s) => s.verified);
  const live = useDebug((s) => !!s.session && s.session.status !== "ended");
  const muted = useDebug((s) => s.muted);
  const files = Object.keys(all).sort();
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [sel, setSel] = useState<{ path: string; line: number } | null>(null);
  // The source line of each breakpoint, so the list says what it stops at.
  const [lines, setLines] = useState<Record<string, string[]>>({});
  useEffect(() => {
    let alive = true;
    for (const f of files) {
      if (lines[f]) continue;
      api.read(root, f).then((c) => alive && c.text != null && setLines((l) => ({ ...l, [f]: c.text!.split("\n") })), () => {});
    }
    return () => { alive = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [files.join("|"), root]);

  const total = files.reduce((n, f) => n + all[f].length, 0);
  const removeAll = async () => {
    if (await confirmDialog(t("Remove all breakpoints?"), `${total} ${t("breakpoints in")} ${files.length} ${t("files")}`, { ok: t("Remove All"), danger: true })) removeAllBreakpoints();
  };
  const selected = sel && all[sel.path]?.find((b) => b.line === sel.line);

  if (!total) {
    return (
      <Empty title={t("No breakpoints")}>
        <span className="subtle">{t("Click left of a line number in a Java file to set one.")}</span>
      </Empty>
    );
  }

  return (
    <div className="col fill">
      <div className="toolbar" role="toolbar" aria-label={t("Breakpoint actions")} style={{ borderBottom: "1px solid var(--border)" }}>
        <IconButton icon="delete" size="small" title={t("Remove Breakpoint")} shortcut="⌫" disabled={!selected} onClick={() => sel && (removeBreakpoint(sel.path, sel.line), setSel(null))} />
        <IconButton icon="edit" size="small" title={t("Edit Condition…")} disabled={!selected} onClick={() => sel && selected && editCondition(sel.path, selected)} />
        <span className="sep" />
        <button className="btn small" onClick={() => setAllEnabled(true)}>{t("Enable All")}</button>
        <button className="btn small" onClick={() => setAllEnabled(false)}>{t("Disable All")}</button>
        <button className="btn small" onClick={removeAll}>{t("Remove All")}</button>
        <span className="grow" />
        {muted && <span className="chip warning">{t("Muted")}</span>}
      </div>
      <div className="tree fill" role="tree" aria-label={t("Breakpoints")} tabIndex={0} style={{ overflowX: "hidden" }}
        onKeyDown={(e) => {
          if (!sel) return;
          if (e.key === "Backspace" || e.key === "Delete") { e.preventDefault(); removeBreakpoint(sel.path, sel.line); setSel(null); }
          else if (e.key === "Enter") { e.preventDefault(); openFile(sel.path, sel.line); }
          else if (e.key === " " && selected) { e.preventDefault(); setEnabled(sel.path, sel.line, selected.enabled === false); }
        }}>
        {files.map((f) => {
          const name = f.split("/").pop()!;
          const dir = f.slice(0, f.length - name.length - 1);
          const list = all[f];
          const open = !collapsed.has(f);
          let sent = 0;
          return (
            <div key={f} role="group">
              <div className="tree-row" role="treeitem" aria-expanded={open} title={f}
                onClick={() => setCollapsed((c) => { const n = new Set(c); n.has(f) ? n.delete(f) : n.add(f); return n; })}>
                <Icon name={open ? "chevron-down" : "chevron-right"} size={14} />
                <Check on={list.every((b) => b.enabled !== false)} mixed={list.some((b) => b.enabled === false) && list.some((b) => b.enabled !== false)}
                  onChange={(on) => list.forEach((b) => setEnabled(f, b.line, on))} />
                <Icon name={fileIcon(name)} />
                <span className="label" style={{ minWidth: "3em", fontWeight: 600 }}>{name}</span>
                {dir && <span className="detail small">{dir}</span>}
                <span className="count small">{list.length}</span>
              </div>
              {open && list.map((b) => {
                const on = b.enabled !== false;
                const state = !on ? "disabled" : muted ? "muted" : !live ? "set" : verified[f]?.[sent] ? "verified" : "unverified";
                if (on) sent++;
                const isSel = sel?.path === f && sel.line === b.line;
                const code = lines[f]?.[b.line - 1]?.trim();
                return (
                  <div key={b.line} role="treeitem" aria-selected={isSel} className={cx("tree-row", isSel && "selected", !on && "dim")} style={{ paddingLeft: 30 }}
                    onClick={() => setSel({ path: f, line: b.line })} onDoubleClick={() => openFile(f, b.line)}>
                    <Check on={on} onChange={(v) => setEnabled(f, b.line, v)} />
                    <span className={cx("cm-bp", state, b.condition && "conditional")} style={{ flex: "none" }} />
                    <span className="label" style={{ flex: "none" }}>{t("Line")} {b.line}</span>
                    {code && <span className="detail mono small">{code}</span>}
                    {b.condition && (
                      <button className="chip button mono small" style={{ flex: "0 1 auto", minWidth: 0, overflow: "hidden" }} title={t("Edit Condition…")}
                        onClick={(e) => { e.stopPropagation(); editCondition(f, b); }}>
                        if {b.condition}
                      </button>
                    )}
                    <span className="row-actions">
                      <IconButton icon="edit" size="small" title={t("Edit Condition…")} onClick={(e) => { e.stopPropagation(); editCondition(f, b); }} />
                      <IconButton icon="close" size="small" title={t("Remove Breakpoint")} onClick={(e) => { e.stopPropagation(); removeBreakpoint(f, b.line); }} />
                    </span>
                  </div>
                );
              })}
            </div>
          );
        })}
      </div>
    </div>
  );
}
