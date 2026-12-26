// Definition, hover, rename and formatting from language servers.
import { hoverTooltip, type EditorView } from "@codemirror/view";
import type { Extension } from "@codemirror/state";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type LspQuery } from "../../lib/ipc";
import { get } from "../../lib/store";
import { closeTab, fail, notify, openFile, refreshGit } from "../../lib/actions";
import { inputDialog } from "../../lib/prompt";
import { t } from "../../lib/i18n";
import { docHtml, lspServerFor, offset, usable, version } from "./lsp";
import { applyEdits, planEdit, relativePath, type Range, type TextEdit, type WorkspaceEdit } from "./workspaceEdit";

/** Editors on screen (also in background tabs), by project-relative path. */
export const editors = new Map<string, { root: string; view: EditorView }>();

export const hasServer = (root: string, path: string) => {
  const s = lspServerFor(path);
  return !!s && !!root && usable(root, s);
};

function ask<T>(view: EditorView, root: string, path: string, query: LspQuery): Promise<T | null> {
  return api.lspQuery<T>(root, path, view.state.field(version), view.state.doc.toString(), query);
}
const position = (view: EditorView, pos: number) => {
  const line = view.state.doc.lineAt(pos);
  return { line: line.number - 1, character: pos - line.from };
};

export interface Target { path: string; line: number; col: number }

/** Where the symbol is declared; "outside" for libraries, null when the server doesn't know. */
export async function definition(view: EditorView, root: string, path: string, pos: number): Promise<Target[] | "outside" | null> {
  if (!hasServer(root, path)) return null;
  const res = await ask<any>(view, root, path, { type: "definition", ...position(view, pos) }).catch(() => null);
  const list = (Array.isArray(res) ? res : res ? [res] : []) as Record<string, any>[];
  const found: Target[] = [];
  for (const l of list) {
    const p = relativePath(l.targetUri ?? l.uri, root);
    const range = (l.targetSelectionRange ?? l.range) as Range;
    if (p != null && range) found.push({ path: p, line: range.start.line + 1, col: range.start.character });
  }
  return found.length ? found : list.length ? "outside" : null;
}

function hoverHtml(contents: unknown): string {
  if (!contents) return "";
  if (Array.isArray(contents)) return contents.map(hoverHtml).filter(Boolean).join("");
  if (typeof contents === "string") return docHtml({ kind: "markdown", value: contents });
  const c = contents as { kind?: string; language?: string; value?: string };
  if (c.language) return docHtml({ kind: "markdown", value: `\`\`\`${c.language}\n${c.value ?? ""}\n\`\`\`` });
  return docHtml(c);
}

/** Type and documentation of the symbol under the mouse. */
export function lspHover(root: string, path: string): Extension {
  if (!lspServerFor(path) || !root) return [];
  return hoverTooltip(async (view, pos) => {
    if (!hasServer(root, path)) return null;
    const word = view.state.wordAt(pos);
    if (!word) return null;
    const res = await ask<{ contents?: unknown }>(view, root, path, { type: "hover", ...position(view, pos) }).catch(() => null);
    const html = hoverHtml(res?.contents);
    if (!html.trim()) return null;
    return {
      pos: word.from,
      end: word.to,
      above: true,
      create: () => {
        const dom = document.createElement("div");
        dom.className = "cm-lsp-info cm-lsp-hover md-preview";
        dom.innerHTML = html;
        // A link must not replace the app's own page.
        dom.addEventListener("click", (e) => {
          const a = (e.target as HTMLElement).closest("a");
          if (!a) return;
          e.preventDefault();
          if (/^https?:/.test(a.href)) openUrl(a.href).catch(() => {});
        });
        return { dom };
      },
    };
  }, { hoverTime: 450 });
}

function changesFor(view: EditorView, edits: TextEdit[]) {
  const doc = view.state.doc;
  const out = edits.map((e) => ({
    from: offset(doc, e.range.start),
    to: e.range.end.line >= doc.lines ? doc.length : offset(doc, e.range.end),
    insert: e.newText.replace(/\r\n/g, "\n"),
  }));
  return out.some((c) => c.from == null || c.to == null) ? null : (out as { from: number; to: number; insert: string }[]);
}

export async function formatFile(view: EditorView, root: string, path: string) {
  if (!hasServer(root, path)) return notify("info", t("Formatting needs a language server for this file type."));
  const doc = view.state.doc;
  try {
    const edits = await ask<TextEdit[]>(view, root, path, { type: "format", tabSize: get().prefs.tabSize });
    if (!edits) return notify("info", t("This language server can't format."));
    if (view.state.doc !== doc) return notify("info", t("The file changed in the meantime. Please try again."));
    const changes = changesFor(view, edits);
    if (changes?.length) view.dispatch({ changes, userEvent: "format" });
  } catch (e) {
    fail(e, "Can't format the file");
  }
}

export async function renameSymbol(view: EditorView, root: string, path: string) {
  if (!hasServer(root, path)) return notify("info", t("Renaming needs a language server for this file type."));
  const pos = view.state.selection.main.head;
  const word = view.state.wordAt(pos);
  if (!word) return notify("info", t("Place the caret on the symbol to rename."));
  const old = view.state.sliceDoc(word.from, word.to);
  const name = (await inputDialog(t("Rename “{name}”").replace("{name}", old), { value: old, ok: t("Rename"), select: [0, old.length] }))?.trim();
  if (!name || name === old) return view.focus();
  try {
    // The server reads closed files from disk, but knows open ones only as far as we told it.
    const before = [...editors].filter(([, e]) => e.root === root).map(([p, e]) => [p, e.view.state.doc] as const);
    const edit = await ask<WorkspaceEdit>(view, root, path, { type: "rename", ...position(view, pos), newName: name });
    if (!edit) return notify("info", t("This symbol can't be renamed."));
    const plan = planEdit(edit, root);
    if (!plan) return notify("warning", t("Can't rename the symbol"), t("The change would reach outside the project or needs a step HIDE doesn't support."));
    if (!plan.files.size) return notify("info", t("This symbol can't be renamed."));
    // First work everything out, then write: no half-renamed project when one file doesn't fit.
    const writes: { path: string; text: string; was: string }[] = [];
    const views: { view: EditorView; changes: { from: number; to: number; insert: string }[] }[] = [];
    for (const [p, edits] of plan.files) {
      const open = editors.get(p);
      if (open && open.root === root) {
        if (before.find(([q]) => q === p)?.[1] !== open.view.state.doc) throw new Error(t("The file changed in the meantime. Please try again."));
        const changes = changesFor(open.view, edits);
        if (!changes) throw new Error(p);
        views.push({ view: open.view, changes });
      } else {
        const was = (await api.read(root, p)).text;
        const text = was == null ? null : applyEdits(was, edits);
        if (text == null) throw new Error(p);
        writes.push({ path: p, text, was: was! });
      }
    }
    const done: typeof writes = [];
    try {
      for (const w of writes) {
        await api.write(root, w.path, w.text);
        done.push(w);
      }
    } catch (e) {
      for (const w of done) await api.write(root, w.path, w.was).catch(() => {});
      throw e;
    }
    for (const v of views) v.view.dispatch({ changes: v.changes, userEvent: "rename" });
    for (const m of plan.moves) {
      const open = editors.get(m.from);
      if (open) await api.write(root, m.from, open.view.state.doc.toString());
      await api.rename(root, m.from, m.to);
      if (open) { closeTab(`file:${m.from}`); openFile(m.to); }
    }
    refreshGit();
    notify("success", `${old} → ${name}`, `${plan.files.size} ${t("files")}`);
  } catch (e) {
    fail(e, "Can't rename the symbol");
  }
}
