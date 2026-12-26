// Edits a language server asks for (rename, formatting), across open and closed files.
export interface Pos { line: number; character: number }
export interface Range { start: Pos; end: Pos }
export interface TextEdit { range: Range; newText: string }
export interface WorkspaceEdit { changes?: Record<string, TextEdit[]>; documentChanges?: Record<string, any>[] }

/** `file:` URI → path relative to the project, or null when it lies outside. */
export function relativePath(uri: string, root: string): string | null {
  try {
    const u = new URL(uri);
    if (u.protocol !== "file:") return null;
    const p = decodeURIComponent(u.pathname);
    return p.startsWith(`${root}/`) ? p.slice(root.length + 1) : null;
  } catch {
    return null;
  }
}

/** Applies edits to a text, keeping its line endings. Null when they don't fit the text. */
export function applyEdits(text: string, edits: TextEdit[]): string | null {
  const starts = [0];
  for (const m of text.matchAll(/\r\n|\n|\r/g)) starts.push(m.index + m[0].length);
  const at = (p: Pos) => {
    // The end of a whole-file replacement may lie one line below the last.
    if (p.line === starts.length) return text.length;
    if (p.line < 0 || p.line > starts.length) return null;
    let end = starts[p.line + 1] ?? text.length;
    while (end > starts[p.line] && /[\r\n]/.test(text[end - 1])) end--;
    return Math.min(starts[p.line] + p.character, end);
  };
  const eol = /\r\n/.test(text) ? "\r\n" : "\n";
  const list = edits.map((e) => ({ from: at(e.range.start), to: at(e.range.end), insert: e.newText.replace(/\r\n|\n/g, eol) }));
  list.sort((a, b) => a.from! - b.from!);
  let out = "", pos = 0;
  for (const e of list) {
    if (e.from == null || e.to == null || e.from < pos || e.to < e.from) return null;
    out += text.slice(pos, e.from) + e.insert;
    pos = e.to;
  }
  return out + text.slice(pos);
}

/** What a workspace edit does, by project file. Null when it leaves the project or can't be done here. */
export function planEdit(edit: WorkspaceEdit, root: string): { files: Map<string, TextEdit[]>; moves: { from: string; to: string }[] } | null {
  const files = new Map<string, TextEdit[]>();
  const moves: { from: string; to: string }[] = [];
  const add = (uri: string, edits: TextEdit[]) => {
    const p = relativePath(uri, root);
    if (p == null) return false;
    files.set(p, [...(files.get(p) ?? []), ...edits]);
    return true;
  };
  if (edit.documentChanges?.length) {
    for (const c of edit.documentChanges) {
      if (c.kind === "rename") {
        const from = relativePath(c.oldUri, root), to = relativePath(c.newUri, root);
        if (from == null || to == null) return null;
        moves.push({ from, to });
      } else if (c.kind || !c.textDocument) return null;
      // Edits after a move would address the new name.
      else if (moves.length || !add(c.textDocument.uri, c.edits)) return null;
    }
  } else {
    for (const [uri, edits] of Object.entries(edit.changes ?? {})) if (!add(uri, edits)) return null;
  }
  return { files, moves };
}
