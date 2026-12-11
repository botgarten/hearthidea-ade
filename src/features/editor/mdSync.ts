import { marked } from "marked";
import DOMPurify from "dompurify";

/** A point that exists both in the source (line, 1-based, fractions allowed) and in the preview (pixels from its top). */
export interface Anchor { line: number; top: number }

/** Markdown as HTML with every top-level block wrapped in `<div class="md-block" data-line="N">` (N = first source line). */
export function renderMarkdown(text: string): string {
  const tokens = marked.lexer(text);
  let line = 1;
  let html = "";
  for (const token of tokens) {
    if (token.type !== "space") {
      const one = Object.assign([token], { links: tokens.links });
      html += `<div class="md-block" data-line="${line}">${marked.parser(one)}</div>`;
    }
    line += token.raw.split("\n").length - 1;
  }
  return DOMPurify.sanitize(html);
}

/** The blocks of a rendered preview with their position, sorted by line and top, ended by `endLine`/`endTop`. */
export function readAnchors(preview: HTMLElement, endLine: number): Anchor[] {
  const base = preview.getBoundingClientRect().top - preview.scrollTop;
  const anchors: Anchor[] = [];
  for (const block of preview.querySelectorAll<HTMLElement>(":scope > .md-block")) {
    const first = block.firstElementChild;
    const line = Number(block.dataset.line);
    if (!first || !Number.isFinite(line)) continue;
    const margin = parseFloat(getComputedStyle(first).marginTop) || 0;
    anchors.push({ line, top: first.getBoundingClientRect().top - base - margin });
  }
  const last = preview.lastElementChild?.lastElementChild;
  anchors.push({ line: endLine, top: last ? Math.max(last.getBoundingClientRect().bottom - base, anchors.at(-1)?.top ?? 0) : preview.scrollHeight });
  return anchors;
}

function interpolate(anchors: Anchor[], from: "line" | "top", to: "line" | "top", value: number): number {
  if (anchors.length < 2) return 0;
  let lo = 0;
  let hi = anchors.length - 1;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (anchors[mid][from] <= value) lo = mid;
    else hi = mid;
  }
  const a = anchors[lo];
  const b = anchors[hi];
  const span = b[from] - a[from];
  if (span <= 0) return a[to];
  const f = Math.min(1, Math.max(0, (value - a[from]) / span));
  return a[to] + f * (b[to] - a[to]);
}

/** Preview scroll position (px) that shows the given source line at its top. */
export const topForLine = (anchors: Anchor[], line: number) => interpolate(anchors, "line", "top", line);
/** Source line (fractional) at the top of a preview scrolled to `top` px. */
export const lineForTop = (anchors: Anchor[], top: number) => interpolate(anchors, "top", "line", top);
