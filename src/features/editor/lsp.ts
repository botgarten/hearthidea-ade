// Code completion from language servers (crates/hearth-lsp): document sync, the CodeMirror
// completion source, LSP snippets and auto-import edits.
import { StateField, type Extension, type Text } from "@codemirror/state";
import { EditorView, ViewPlugin, type ViewUpdate } from "@codemirror/view";
import {
  autocompletion, completeFromList, pickedCompletion, snippet,
  type Completion, type CompletionContext, type CompletionResult, type CompletionSource,
} from "@codemirror/autocomplete";
import { marked } from "marked";
import DOMPurify from "dompurify";
import { api, on, type LspEvent, type LspItem, type LspServerId } from "../../lib/ipc";
import { notify } from "../../lib/actions";
import { openSettings } from "../../lib/mainMenu";
import { t } from "../../lib/i18n";

/** The server for a file (mirrors `ServerId::for_path` in Rust). */
export function lspServerFor(path: string): LspServerId | null {
  const name = path.toLowerCase().split("/").pop() ?? "";
  // Spring Boot config: Spring Tools (YAML falls back to the YAML server in Rust when it's missing).
  if (/^(application|bootstrap)(-[^.]+)?\.properties$/.test(name)) return "spring";
  const m = /\.([^./]+)$/.exec(name);
  switch (m?.[1]) {
    case "java": return "java";
    case "js": case "mjs": case "cjs": case "jsx": case "ts": case "mts": case "cts": case "tsx": return "typescript";
    case "go": return "go";
    case "rs": return "rust";
    case "yml": case "yaml": return "yaml";
    default: return null;
  }
}

// ---------- Server state (from "lsp" events) ----------

const states = new Map<string, LspEvent["state"]>();
const warned = new Set<string>();
let listening = false;
function listen() {
  if (listening) return;
  listening = true;
  on<LspEvent>("lsp", (e) => {
    states.set(`${e.root}\n${e.server}`, e.state);
    if ((e.state === "missing" || e.state === "error") && !warned.has(e.server)) {
      warned.add(e.server);
      const action = { label: t("Language Servers…"), run: () => openSettings("languageServers") };
      if (e.state === "missing") notify("info", t("Code completion needs a language server"), e.message ?? undefined, action);
      else notify("warning", t("The language server failed to start"), e.message ?? undefined, action);
    }
    if (e.state === "ready") warned.delete(e.server);
  });
}
/** False while the server starts, is missing or failed (unknown counts as usable: it may run already). */
const usable = (root: string, server: LspServerId) => (states.get(`${root}\n${server}`) ?? "ready") === "ready";

// ---------- Document versions and sync ----------

/** Counts document changes; the server's copy is kept at this version. */
const version = StateField.define<number>({
  create: () => 1,
  update: (v, tr) => (tr.docChanged ? v + 1 : v),
});

function syncPlugin(root: string, path: string) {
  return ViewPlugin.fromClass(class {
    timer = 0;
    constructor(readonly view: EditorView) {
      api.lspChange(root, path, view.state.field(version), view.state.doc.toString()).catch(() => {});
    }
    update(u: ViewUpdate) {
      if (!u.docChanged) return;
      window.clearTimeout(this.timer);
      this.timer = window.setTimeout(() => {
        api.lspChange(root, path, this.view.state.field(version), this.view.state.doc.toString()).catch(() => {});
      }, 300);
    }
    destroy() {
      window.clearTimeout(this.timer);
      api.lspClose(root, path).catch(() => {});
    }
  });
}

// ---------- LSP → CodeMirror ----------

interface Pos { line: number; character: number }
interface Range { start: Pos; end: Pos }
interface TextEdit { range: Range; newText: string }

function offset(doc: Text, p: Pos): number | null {
  if (p.line < 0 || p.line >= doc.lines) return null;
  const l = doc.line(p.line + 1);
  return l.from + Math.min(Math.max(0, p.character), l.length);
}

/** LSP snippet syntax → CodeMirror's `snippet()` template (tab stops, placeholders, choices). */
export function lspSnippetToCm(src: string): string {
  let i = 0;
  const escape = (c: string) => (c === "{" || c === "}" ? "\\" + c : c);
  // Reads up to an unescaped `}` (or the end); nested placeholders become plain text when `flat`.
  const parse = (flat: boolean, inner: boolean): string => {
    let out = "";
    while (i < src.length) {
      const c = src[i];
      if (c === "\\" && i + 1 < src.length && "$}\\,|".includes(src[i + 1])) {
        out += flat ? src[i + 1] : escape(src[i + 1]);
        i += 2;
      } else if (inner && c === "}") {
        return out;
      } else if (c === "$") {
        out += dollar(flat);
      } else {
        out += flat ? c : escape(c);
        i++;
      }
    }
    return out;
  };
  const dollar = (flat: boolean): string => {
    const rest = src.slice(i);
    let m = /^\$(\d+)/.exec(rest) ?? /^\$\{(\d+)\}/.exec(rest);
    if (m) {
      i += m[0].length;
      return flat ? "" : `\${${m[1]}}`;
    }
    m = /^\$\{(\d+)\|((?:\\.|[^|\\])*)\|\}/.exec(rest);
    if (m) {
      i += m[0].length;
      const first = m[2].split(/(?<!\\),/)[0].replace(/\\(.)/g, "$1");
      return flat ? first : `\${${m[1]}:${first.replace(/[{}]/g, "")}}`;
    }
    m = /^\$\{(\d+):/.exec(rest);
    if (m) {
      i += m[0].length;
      const text = parse(true, true);
      i++; // the closing brace
      return flat ? text : `\${${m[1]}:${text.replace(/[{}]/g, "")}}`;
    }
    m = /^\$\{[A-Za-z_]\w*:/.exec(rest);
    if (m) {
      i += m[0].length;
      const text = parse(true, true);
      i++;
      return flat ? text : text.replace(/[{}]/g, (b) => "\\" + b);
    }
    m = /^\$\{[A-Za-z_]\w*\}/.exec(rest) ?? /^\$[A-Za-z_]\w*/.exec(rest);
    if (m) {
      i += m[0].length;
      return "";
    }
    i++;
    return "$";
  };
  return parse(false, false);
}

const KIND: Record<number, string> = {
  1: "text", 2: "method", 3: "function", 4: "function", 5: "property", 6: "variable", 7: "class", 8: "interface",
  9: "namespace", 10: "property", 11: "constant", 12: "constant", 13: "enum", 14: "keyword", 15: "text", 16: "constant",
  17: "text", 18: "text", 19: "namespace", 20: "enum", 21: "constant", 22: "class", 23: "keyword", 24: "keyword", 25: "type",
};

function docHtml(item: LspItem): string {
  const doc = item.documentation as string | { kind?: string; value?: string } | undefined;
  if (!doc) return "";
  if (typeof doc === "string") return `<pre>${escapeHtml(doc)}</pre>`;
  if (doc.kind === "markdown") return DOMPurify.sanitize(marked.parse(doc.value ?? "", { async: false }) as string);
  return `<pre>${escapeHtml(doc.value ?? "")}</pre>`;
}
const escapeHtml = (s: string) => s.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]!);

/** Applies edits that lie before `limit` (auto-imports) and were computed for the current text. */
function applyExtraEdits(view: EditorView, edits: TextEdit[] | undefined, limit: number) {
  if (!edits?.length) return;
  const doc = view.state.doc;
  const changes = edits
    .map((e) => ({ from: offset(doc, e.range.start), to: offset(doc, e.range.end), insert: e.newText }))
    .filter((c): c is { from: number; to: number; insert: string } => c.from != null && c.to != null && c.to <= limit);
  if (changes.length) view.dispatch({ changes, userEvent: "input.complete" });
}

function toCompletion(root: string, path: string, item: LspItem, boost: number): Completion {
  let resolved: Promise<LspItem> | null = null;
  let done: LspItem | null = null;
  const resolve = () => (resolved ??= api.lspResolve(root, path, item).catch(() => item).then((r) => (done = r)));
  const details = item.labelDetails as { detail?: string; description?: string } | undefined;
  return {
    // CodeMirror filters on the label; tsserver's `?.foo` style filter texts start before the word.
    label: typeof item.filterText === "string" && /^[\w$]/.test(item.filterText) ? item.filterText : item.label,
    displayLabel: item.label + (details?.detail ?? ""),
    detail: details?.description ?? (item.detail as string | undefined)?.split("\n")[0],
    type: KIND[item.kind as number] ?? "text",
    sortText: (item.sortText as string | undefined) ?? item.label,
    boost,
    info: async () => {
      const r = item.documentation ? item : await resolve();
      const detail = (r.detail as string | undefined) ?? "";
      const html = docHtml(r);
      if (!html && !detail) return null;
      const dom = document.createElement("div");
      dom.className = "cm-lsp-info md-preview";
      dom.innerHTML = (detail ? `<pre class="cm-lsp-detail">${escapeHtml(detail)}</pre>` : "") + html;
      return dom;
    },
    apply: (view, completion, from, to) => {
      const te = item.textEdit as (TextEdit & { insert?: Range }) | undefined;
      let start = from;
      const text = te?.newText ?? (item.insertText as string | undefined) ?? item.label;
      const range = te?.range ?? te?.insert;
      if (range) {
        const p = offset(view.state.doc, range.start);
        if (p != null && p <= from) start = p;
      }
      if (item.insertTextFormat === 2) {
        snippet(lspSnippetToCm(text))(view, completion, start, to);
      } else {
        view.dispatch({
          changes: { from: start, to, insert: text },
          selection: { anchor: start + text.length },
          annotations: pickedCompletion.of(completion),
          userEvent: "input.complete",
        });
      }
      // Auto-imports: from the item, or (jdtls, tsserver) only after resolving it.
      const extra = (r: LspItem) => applyExtraEdits(view, r.additionalTextEdits as TextEdit[] | undefined, start);
      if (item.additionalTextEdits) extra(item);
      else if (done) extra(done);
      else resolve().then(extra);
    },
  };
}

/** Completion from the file's language server, or the language's own completions until it runs. */
function lspSource(root: string, path: string, server: LspServerId): CompletionSource {
  return async (ctx: CompletionContext): Promise<CompletionResult | null> => {
    if (!usable(root, server)) return fallback(ctx);
    const word = ctx.matchBefore(/[\w$]*/)!;
    const prev = ctx.state.sliceDoc(word.from - 1, word.from);
    let trigger: string | undefined;
    if (word.from === word.to) {
      if (/[.:>@/<"'#]/.test(prev)) trigger = prev;
      else if (!ctx.explicit) return null;
    }
    const line = ctx.state.doc.lineAt(ctx.pos);
    const res = await api
      .lspComplete(root, path, ctx.state.field(version), ctx.state.doc.toString(), line.number - 1, ctx.pos - line.from, trigger)
      .catch(() => null);
    if (ctx.aborted) return null;
    if (!res) return fallback(ctx);
    if (!res.items.length) return null;
    const sorted = [...res.items].sort((a, b) => ((a.sortText as string) ?? a.label).localeCompare((b.sortText as string) ?? b.label));
    const n = Math.max(1, sorted.length - 1);
    return {
      from: word.from,
      options: sorted.map((item, i) => toCompletion(root, path, item, Math.round(50 - (100 * i) / n))),
      validFor: res.isIncomplete ? undefined : /^[\w$]*$/,
    };
  };
}

async function fallback(ctx: CompletionContext): Promise<CompletionResult | null> {
  for (const s of ctx.state.languageDataAt<CompletionSource | readonly (string | Completion)[]>("autocomplete", ctx.pos)) {
    const r = await (typeof s === "function" ? s(ctx) : completeFromList(s)(ctx));
    if (r) return r;
  }
  return null;
}

/** Completion for an editor: language-server backed where a server exists for the file. */
export function completion(root: string, path: string): Extension {
  const server = lspServerFor(path);
  if (!server || !root) return autocompletion();
  listen();
  return [version, syncPlugin(root, path), autocompletion({ override: [lspSource(root, path, server)] })];
}

/** Tells the file's server that it was saved. */
export function lspSaved(root: string, path: string) {
  if (lspServerFor(path)) api.lspSaved(root, path).catch(() => {});
}
