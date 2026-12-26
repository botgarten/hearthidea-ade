// Unified diffs as lines, with the changed part of modified lines and jump targets.

export interface DiffLine {
  kind: "add" | "del" | "ctx" | "hunk" | "meta";
  text: string;
  old?: number;
  neu?: number;
  /** File the line belongs to (project-relative), from the diff's own headers. */
  path?: string;
  /** Changed part of a modified line: [from, to). */
  word?: [number, number];
}

const fileOf = (raw: string) => {
  const p = raw.slice(4).split("\t")[0].replace(/^"(.*)"$/, "$1");
  return p === "/dev/null" ? undefined : p.replace(/^[ab]\//, "");
};

export function parseDiff(diff: string, path?: string): DiffLine[] {
  const out: DiffLine[] = [];
  let o = 0, n = 0;
  // Lines the current hunk still has: inside it, "--- x" is a removed line "-- x", not a header.
  let oldLeft = 0, newLeft = 0;
  let file = path;
  const lines = diff.split("\n");
  if (lines.at(-1) === "") lines.pop();
  for (const raw of lines) {
    const hunk = oldLeft <= 0 && newLeft <= 0 ? /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/.exec(raw) : null;
    if (hunk) {
      o = Number(hunk[1]);
      n = Number(hunk[3]);
      oldLeft = Number(hunk[2] ?? 1);
      newLeft = Number(hunk[4] ?? 1);
      out.push({ kind: "hunk", text: raw, path: file });
    } else if (raw.startsWith("\\")) {
      out.push({ kind: "meta", text: raw, path: file });
    } else if (oldLeft > 0 || newLeft > 0) {
      if (raw.startsWith("+")) { out.push({ kind: "add", text: raw.slice(1), neu: n++, path: file }); newLeft--; }
      else if (raw.startsWith("-")) { out.push({ kind: "del", text: raw.slice(1), old: o++, path: file }); oldLeft--; }
      else { out.push({ kind: "ctx", text: raw.slice(1), old: o++, neu: n++, path: file }); oldLeft--; newLeft--; }
    } else {
      if (raw.startsWith("diff ")) file = path;
      else if (raw.startsWith("--- ")) file = fileOf(raw) ?? file;
      else if (raw.startsWith("+++ ")) file = fileOf(raw) ?? file;
      out.push({ kind: "meta", text: raw, path: file });
    }
  }
  markWords(out);
  return out;
}

/** The part that differs between two versions of a line; null when (almost) everything does. */
export function changedRange(a: string, b: string): { a: [number, number]; b: [number, number] } | null {
  const max = Math.min(a.length, b.length);
  let s = 0;
  while (s < max && a[s] === b[s]) s++;
  let e = 0;
  while (e < max - s && a[a.length - 1 - e] === b[b.length - 1 - e]) e++;
  // Whole words read better than single characters.
  const word = /[\w$]/;
  while (s > 0 && word.test(a[s - 1]) && (word.test(a[s] ?? "") || word.test(b[s] ?? ""))) s--;
  while (e > 0 && word.test(a[a.length - e]) && (word.test(a[a.length - e - 1] ?? "") || word.test(b[b.length - e - 1] ?? ""))) e--;
  const kept = a.slice(0, s).trim().length + a.slice(a.length - e).trim().length;
  if (kept * 3 < Math.max(a.trim().length, b.trim().length)) return null;
  return { a: [s, Math.max(s, a.length - e)], b: [s, Math.max(s, b.length - e)] };
}

/** Pairs removed with added lines where a block replaces as many lines as it removes. */
function markWords(lines: DiffLine[]) {
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].kind !== "del") continue;
    let d = i;
    while (lines[d]?.kind === "del") d++;
    let a = d;
    while (lines[a]?.kind === "add") a++;
    if (a - d === d - i) {
      for (let k = 0; k < d - i; k++) {
        const r = changedRange(lines[i + k].text, lines[d + k].text);
        if (r) { lines[i + k].word = r.a; lines[d + k].word = r.b; }
      }
    }
    i = a - 1;
  }
}

/** Index of the first line of every block of changes. */
export function changeStarts(lines: DiffLine[]): number[] {
  const changed = (l?: DiffLine) => l?.kind === "add" || l?.kind === "del";
  return lines.flatMap((l, i) => (changed(l) && !changed(lines[i - 1]) ? [i] : []));
}

export interface Span { from: number; to: number; cls: string }

/** Cuts a line into pieces with their syntax class and whether they are in the changed part. */
export function segments(text: string, spans: Span[], word?: [number, number]): { text: string; cls?: string; word: boolean }[] {
  const cuts = new Set([0, text.length]);
  for (const s of spans) { cuts.add(s.from); cuts.add(s.to); }
  if (word) { cuts.add(word[0]); cuts.add(word[1]); }
  const at = [...cuts].filter((c) => c >= 0 && c <= text.length).sort((a, b) => a - b);
  return at.slice(0, -1).map((from, i) => ({
    text: text.slice(from, at[i + 1]),
    cls: spans.find((s) => s.from <= from && s.to >= at[i + 1])?.cls,
    word: !!word && word[0] <= from && word[1] >= at[i + 1],
  }));
}
