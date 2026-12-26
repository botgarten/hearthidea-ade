// Comments on lines of a diff, collected per project and sent to an agent in one message.
import { useSyncExternalStore } from "react";
import type { DiffLine } from "./diffModel";

export interface ReviewComment {
  id: string;
  path: string;
  line: number;
  /** "old" for removed lines, which only exist before the change. */
  side: "new" | "old";
  /** The commented line, to recognise it (and to tell the agent) when numbers move. */
  code: string;
  text: string;
}

const EMPTY: ReviewComment[] = [];
const cache = new Map<string, ReviewComment[]>();
const subs = new Set<() => void>();
const key = (root: string) => `hearth2:review:${root}`;

export function commentsOf(root: string): ReviewComment[] {
  const known = cache.get(root);
  if (known) return known;
  let list = EMPTY;
  try {
    const v = JSON.parse(localStorage.getItem(key(root)) ?? "[]");
    if (Array.isArray(v) && v.length) list = v;
  } catch { /* unreadable: start empty */ }
  cache.set(root, list);
  return list;
}

function store(root: string, list: ReviewComment[]) {
  cache.set(root, list);
  if (list.length) localStorage.setItem(key(root), JSON.stringify(list));
  else localStorage.removeItem(key(root));
  subs.forEach((f) => f());
}

export function saveComment(root: string, c: Omit<ReviewComment, "id"> & { id?: string }) {
  const list = commentsOf(root);
  if (c.id) store(root, list.map((x) => (x.id === c.id ? { ...x, ...c, id: x.id } : x)));
  else store(root, [...list, { ...c, id: crypto.randomUUID() }]);
}
export const removeComments = (root: string, ids: string[]) => store(root, commentsOf(root).filter((c) => !ids.includes(c.id)));

export function useComments(root: string): ReviewComment[] {
  return useSyncExternalStore((f) => { subs.add(f); return () => { subs.delete(f); }; }, () => commentsOf(root));
}

export const canComment = (l: DiffLine) => !!l.path && (l.kind === "add" || l.kind === "del" || l.kind === "ctx");
export const anchorOf = (l: DiffLine) => ({ path: l.path!, side: l.kind === "del" ? "old" as const : "new" as const, line: (l.kind === "del" ? l.old : l.neu)!, code: l.text });

/** Places comments below their line; when lines moved, at the nearest line with the same code. */
export function placeComments(lines: DiffLine[], comments: ReviewComment[]): { at: Map<number, ReviewComment[]>; lost: ReviewComment[] } {
  const at = new Map<number, ReviewComment[]>();
  const lost: ReviewComment[] = [];
  const files = new Set(lines.map((l) => l.path));
  for (const c of comments) {
    if (!files.has(c.path)) continue;
    let best = -1, distance = Infinity;
    lines.forEach((l, i) => {
      if (!canComment(l) || l.path !== c.path || l.text !== c.code) return;
      const a = anchorOf(l);
      if (a.side !== c.side) return;
      const d = Math.abs(a.line - c.line);
      if (d < distance) { best = i; distance = d; }
    });
    if (best < 0) lost.push(c);
    else at.set(best, [...(at.get(best) ?? []), c]);
  }
  return { at, lost };
}

/**
 * The message for the agent. Terminal sessions get it on a single line, so every comment
 * carries its number, place and code itself.
 */
export function reviewPrompt(comments: ReviewComment[]): string {
  const sorted = [...comments].sort((a, b) => a.path.localeCompare(b.path) || a.line - b.line);
  const items = sorted.map((c, i) => {
    const code = c.code.trim().replace(/`/g, "'").slice(0, 160);
    const where = `${c.path}:${c.line}${c.side === "old" ? " (removed line)" : ""}`;
    return `${i + 1}. ${where}${code ? ` \`${code}\`` : ""} — ${c.text.trim()}`;
  });
  return `I reviewed your changes. Please address ${items.length === 1 ? "this comment" : `these ${items.length} comments`}, then summarize what you changed for each:\n\n${items.join("\n")}`;
}
