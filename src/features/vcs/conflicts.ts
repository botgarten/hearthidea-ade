// Conflict markers of a merge, as blocks to decide one by one.
export type Segment =
  | { type: "text"; lines: string[] }
  | { type: "conflict"; ours: string[]; base: string[] | null; theirs: string[]; oursLabel: string; theirsLabel: string };

/** Splits a file at its conflict markers. Null when they are incomplete. */
export function parseConflicts(text: string): Segment[] | null {
  const out: Segment[] = [];
  let plain: string[] = [];
  let c: Extract<Segment, { type: "conflict" }> | null = null;
  let part: "ours" | "base" | "theirs" = "ours";
  const label = (l: string) => l.slice(7).trim();
  for (const l of text.split("\n")) {
    const bare = l.replace(/\r$/, "");
    if (/^<{7}( |$)/.test(bare)) {
      if (c) return null;
      if (plain.length) out.push({ type: "text", lines: plain });
      plain = [];
      c = { type: "conflict", ours: [], base: null, theirs: [], oursLabel: label(bare), theirsLabel: "" };
      part = "ours";
    } else if (c && part === "ours" && /^\|{7}( |$)/.test(bare)) {
      c.base = [];
      part = "base";
    } else if (c && part !== "theirs" && bare === "=======") {
      part = "theirs";
    } else if (c && part === "theirs" && /^>{7}( |$)/.test(bare)) {
      c.theirsLabel = label(bare);
      out.push(c);
      c = null;
    } else if (c) (part === "base" ? c.base! : c[part]).push(l);
    else plain.push(l);
  }
  if (c) return null;
  if (plain.length) out.push({ type: "text", lines: plain });
  return out;
}

/** The file with every conflict replaced by its result, in order. */
export function joinResult(segments: Segment[], results: string[][]): string {
  let n = 0;
  return segments.flatMap((s) => (s.type === "text" ? s.lines : results[n++])).join("\n");
}
