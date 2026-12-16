/** Lays an architecture model out with ELK (layered, orthogonal edges, nested boundaries). */
import type { ElkNode } from "elkjs/lib/elk-api";
import type { ArchModel, ArchNode, Dir } from "./model";

export interface Pt { x: number; y: number }
export interface Box { x: number; y: number; w: number; h: number }
export interface EdgeRoute { points: Pt[]; label?: Box }
export interface Layout {
  nodes: Map<string, Box>;
  groups: Map<string, Box>;
  edges: Map<string, EdgeRoute>;
  w: number;
  h: number;
}

/** Text metrics, shared with the renderer. */
export const T = {
  title: { size: 12.5, weight: 600, line: 16 },
  meta: { size: 10.5, weight: 400, line: 13.5 },
  label: { size: 10.5, weight: 500, line: 13 },
  group: { size: 10, weight: 600 },
  padX: 16,
  padY: 11,
  minW: 128,
  person: 24,
  cap: 7,
  queueCap: 12,
  groupPad: { top: 34, side: 18, bottom: 18 },
};

const UI = '"Inter Variable", Inter, system-ui, sans-serif';
const MONO = '"JetBrains Mono", "JetBrains Mono Variable", ui-monospace, Menlo, monospace';
export const FONTS = { ui: UI, mono: MONO };

let ctx: CanvasRenderingContext2D | null | undefined;
/** Width of a text run; estimated where there is no canvas (tests). */
export function measure(text: string, size: number, weight: number, mono: boolean): number {
  if (ctx === undefined) ctx = typeof document !== "undefined" ? document.createElement("canvas").getContext("2d") : null;
  if (!ctx) return text.length * size * (mono ? 0.6 : 0.56);
  ctx.font = `${weight} ${size}px ${mono ? MONO : UI}`;
  return ctx.measureText(text).width;
}

export function nodeSize(n: ArchNode): { w: number; h: number } {
  const tw = measure(n.title, T.title.size, T.title.weight, false);
  const mw = Math.max(0, ...n.meta.map((m) => measure(m, T.meta.size, T.meta.weight, true)));
  let w = Math.max(T.minW, Math.ceil(Math.max(tw, mw)) + T.padX * 2);
  let h = T.padY * 2 + T.title.line + n.meta.length * T.meta.line + (n.meta.length ? 2 : 0);
  if (n.kind === "person") h += T.person;
  if (n.kind === "database") h += T.cap * 2;
  if (n.kind === "queue") w += T.queueCap * 2;
  if (n.kind === "decision") { w += 24; h += 8; }
  return { w, h: Math.max(h, 40) };
}

function labelSize(lines: string[]): { width: number; height: number } {
  return {
    width: Math.ceil(Math.max(...lines.map((l) => measure(l, T.label.size, T.label.weight, false)))) + 10,
    height: lines.length * T.label.line + 4,
  };
}

const ELK_DIR: Record<Dir, string> = { TB: "DOWN", BT: "UP", LR: "RIGHT", RL: "LEFT" };

let elkInstance: Promise<{ layout: (g: ElkNode) => Promise<ElkNode> }> | null = null;
const elk = () => (elkInstance ??= import("elkjs/lib/elk.bundled.js").then((m) => new m.default()));

/** Elements and boundaries left after hiding some boundaries and kinds. */
export function visible(m: ArchModel, hiddenGroups: Set<string>, hiddenKinds: Set<string>): ArchModel {
  const hiddenG = new Set<string>();
  const hidden = (g?: string): boolean => !!g && (hiddenGroups.has(g) || hidden(m.groups.find((x) => x.id === g)?.parent));
  for (const g of m.groups) if (hidden(g.id)) hiddenG.add(g.id);
  const nodes = m.nodes.filter((n) => !hidden(n.group) && !hiddenKinds.has(n.kind));
  // Boundaries that still hold something.
  const used = new Set<string>();
  const mark = (g?: string) => { for (; g; g = m.groups.find((x) => x.id === g)?.parent) used.add(g); };
  nodes.forEach((n) => mark(n.group));
  const groups = m.groups.filter((g) => used.has(g.id) && !hiddenG.has(g.id));
  const ids = new Set([...nodes.map((n) => n.id), ...groups.map((g) => g.id)]);
  return { ...m, nodes, groups, edges: m.edges.filter((e) => ids.has(e.from) && ids.has(e.to)) };
}

export async function layout(m: ArchModel, dir: Dir): Promise<Layout> {
  const vertical = dir === "TB" || dir === "BT";
  const p = T.groupPad;
  type ElkN = { id: string; width?: number; height?: number; children?: ElkN[]; layoutOptions?: Record<string, string> };
  const byId = new Map<string, ElkN>();
  const root: ElkN & { edges: NonNullable<ElkNode["edges"]> } = {
    id: "__root",
    layoutOptions: {
      "elk.algorithm": "layered",
      "elk.direction": ELK_DIR[dir],
      "elk.hierarchyHandling": "INCLUDE_CHILDREN",
      "elk.edgeRouting": "ORTHOGONAL",
      "elk.json.edgeCoords": "ROOT",
      "elk.json.shapeCoords": "ROOT",
      "elk.layered.spacing.nodeNodeBetweenLayers": vertical ? "64" : "72",
      "elk.layered.spacing.edgeNodeBetweenLayers": "26",
      "elk.layered.spacing.edgeEdgeBetweenLayers": "14",
      "elk.spacing.nodeNode": vertical ? "34" : "28",
      "elk.spacing.edgeNode": "18",
      "elk.spacing.edgeEdge": "12",
      "elk.spacing.edgeLabel": "4",
      "elk.spacing.componentComponent": "56",
      "elk.layered.nodePlacement.strategy": "NETWORK_SIMPLEX",
      "elk.layered.considerModelOrder.strategy": "NODES_AND_EDGES",
      "elk.layered.crossingMinimization.forceNodeModelOrder": "false",
      "elk.edgeLabels.placement": "CENTER",
      "elk.padding": "[top=24,left=24,bottom=24,right=24]",
    },
    children: [],
    edges: [],
  };
  for (const g of m.groups) byId.set(g.id, { id: g.id, children: [], layoutOptions: { "elk.padding": `[top=${p.top},left=${p.side},bottom=${p.bottom},right=${p.side}]` } });
  for (const g of m.groups) (g.parent && byId.has(g.parent) ? byId.get(g.parent)! : root).children!.push(byId.get(g.id)!);
  for (const n of m.nodes) {
    const s = nodeSize(n);
    const e: ElkN = { id: n.id, width: s.w, height: s.h };
    byId.set(n.id, e);
    (n.group && byId.has(n.group) ? byId.get(n.group)! : root).children!.push(e);
  }
  // Boundaries with nothing in them still need a size.
  for (const g of m.groups) { const e = byId.get(g.id)!; if (!e.children!.length) { e.width = 160; e.height = 60; } }
  root.edges = m.edges.map((e) => ({ id: e.id, sources: [e.from], targets: [e.to], labels: e.label.length ? [{ text: e.label.join("\n"), ...labelSize(e.label) }] : [] }));

  const out = await (await elk()).layout(root);

  const nodes = new Map<string, Box>(), groups = new Map<string, Box>(), edges = new Map<string, EdgeRoute>();
  const walk = (n: ElkNode) => {
    for (const c of n.children ?? []) {
      const b = { x: c.x ?? 0, y: c.y ?? 0, w: c.width ?? 0, h: c.height ?? 0 };
      (byId.get(c.id)?.children ? groups : nodes).set(c.id, b);
      walk(c);
    }
  };
  walk(out);
  for (const e of out.edges ?? []) {
    const s = e.sections?.[0];
    if (!s) continue;
    const l = e.labels?.[0];
    const target = nodes.get(e.targets[0]) ?? groups.get(e.targets[0]);
    edges.set(e.id, { points: tidy([s.startPoint, ...(s.bendPoints ?? []), s.endPoint], target), label: l ? { x: l.x ?? 0, y: l.y ?? 0, w: l.width ?? 0, h: l.height ?? 0 } : undefined });
  }
  return { nodes, groups, edges, w: out.width ?? 0, h: out.height ?? 0 };
}

/** ELK's route made strictly orthogonal and free of small steps; the original where that fails. */
export function tidy(pts: Pt[], target?: Box): Pt[] {
  const o = orthogonalize(pts, target);
  return o ? dejog(o, target) : pts;
}

const onTarget = (p: Pt, t: Box | undefined, inset = 6) =>
  !t || (p.x >= t.x + inset - 0.5 && p.x <= t.x + t.w - inset + 0.5 && p.y >= t.y - 1 && p.y <= t.y + t.h + 1) || (p.y >= t.y + inset - 0.5 && p.y <= t.y + t.h - inset + 0.5 && p.x >= t.x - 1 && p.x <= t.x + t.w + 1);

/**
 * Snaps nearly straight segments (ELK drifts a few pixels where edges cross boundaries) and splits real
 * diagonals into two orthogonal legs. Undefined if the end would leave the target.
 */
export function orthogonalize(pts: Pt[], target?: Box, snap = 12): Pt[] | undefined {
  const p = pts.map((q) => ({ ...q }));
  for (let i = 1; i < p.length; i++) {
    const a = p[i - 1], b = p[i];
    const dx = b.x - a.x, dy = b.y - a.y;
    if (Math.abs(dx) < 0.01 || Math.abs(dy) < 0.01) { if (Math.abs(dx) < 0.01) b.x = a.x; else b.y = a.y; continue; }
    if (Math.abs(dx) <= snap && Math.abs(dy) > Math.abs(dx)) {
      const old = b.x;
      for (let j = i; j < p.length && Math.abs(p[j].x - old) < 0.01; j++) p[j].x = a.x;
    } else if (Math.abs(dy) <= snap && Math.abs(dx) > Math.abs(dy)) {
      const old = b.y;
      for (let j = i; j < p.length && Math.abs(p[j].y - old) < 0.01; j++) p[j].y = a.y;
    } else {
      p.splice(i, 0, { x: a.x, y: b.y });
    }
  }
  return onTarget(p[p.length - 1], target) ? p : undefined;
}

/**
 * Removes the small sideways steps ELK leaves where an edge crosses a boundary: the rest of the edge
 * shifts over by the step, as long as it still ends on the target.
 */
export function dejog(pts: Pt[], target?: Box, max = 14): Pt[] {
  const p = pts.map((q) => ({ ...q }));
  for (let i = 1; i + 2 < p.length + 1 && i < p.length - 1; i++) {
    const a = p[i - 1], b = p[i], c = p[i + 1];
    const vertical = Math.abs(a.x - b.x) < 0.01 && Math.abs(b.y - a.y) > 0;
    const horizontal = Math.abs(a.y - b.y) < 0.01 && Math.abs(b.x - a.x) > 0;
    const dx = c.x - b.x, dy = c.y - b.y;
    // A short step across the direction of travel.
    const step = vertical && Math.abs(dy) < 0.01 && Math.abs(dx) <= max ? { x: -dx, y: 0 } : horizontal && Math.abs(dx) < 0.01 && Math.abs(dy) <= max ? { x: 0, y: -dy } : null;
    if (!step) continue;
    const rest = p.slice(i + 1).map((q) => ({ x: q.x + step.x, y: q.y + step.y }));
    if (!onTarget(rest[rest.length - 1], target)) continue;
    p.splice(i + 1, rest.length, ...rest);
    // b and its shifted successor now coincide; drop the duplicate and any straight-through points.
    p.splice(i + 1, 1);
    i--;
  }
  return p.filter((q, i) => {
    if (i === 0 || i === p.length - 1) return true;
    const a = p[i - 1], c = p[i + 1];
    const same = (u: number, v: number) => Math.abs(u - v) < 0.01;
    return !((same(a.x, q.x) && same(q.x, c.x)) || (same(a.y, q.y) && same(q.y, c.y)));
  });
}

// ---------- After the user moved elements ----------

const cx = (b: Box) => b.x + b.w / 2, cy = (b: Box) => b.y + b.h / 2;

/** Whether a horizontal or vertical segment runs through a box (with a small margin). */
function crosses(p: Pt, q: Pt, b: Box, m = 4): boolean {
  const x0 = Math.min(p.x, q.x), x1 = Math.max(p.x, q.x), y0 = Math.min(p.y, q.y), y1 = Math.max(p.y, q.y);
  return x1 > b.x - m && x0 < b.x + b.w + m && y1 > b.y - m && y0 < b.y + b.h + m;
}
const length = (pts: Pt[]) => pts.slice(1).reduce((s, p, i) => s + Math.abs(p.x - pts[i].x) + Math.abs(p.y - pts[i].y), 0);

/**
 * An orthogonal route between two boxes: straight, Z- or L-shaped, whichever runs through the fewest
 * other boxes, then the shortest with the fewest bends.
 */
export function elbow(a: Box, b: Box, obstacles: Box[] = []): Pt[] {
  const down = cy(b) >= cy(a), right = cx(b) >= cx(a);
  const ay = down ? a.y + a.h : a.y, by = down ? b.y : b.y + b.h;
  const ax = right ? a.x + a.w : a.x, bx = right ? b.x : b.x + b.w;
  const c: Pt[][] = [];
  // Straight through the shared span.
  const lo = Math.max(a.x, b.x) + 12, hi = Math.min(a.x + a.w, b.x + b.w) - 12;
  if (lo <= hi && (down ? b.y >= a.y + a.h : a.y >= b.y + b.h)) { const x = Math.min(hi, Math.max(lo, (cx(a) + cx(b)) / 2)); c.push([{ x, y: ay }, { x, y: by }]); }
  const lo2 = Math.max(a.y, b.y) + 10, hi2 = Math.min(a.y + a.h, b.y + b.h) - 10;
  if (lo2 <= hi2 && (right ? b.x >= a.x + a.w : a.x >= b.x + b.w)) { const y = Math.min(hi2, Math.max(lo2, (cy(a) + cy(b)) / 2)); c.push([{ x: ax, y }, { x: bx, y }]); }
  const vGap = down ? b.y - (a.y + a.h) : a.y - (b.y + b.h);
  const hGap = right ? b.x - (a.x + a.w) : a.x - (b.x + b.w);
  // Z shapes through the gap between the boxes.
  if (vGap > 8) { const my = (ay + by) / 2; c.push([{ x: cx(a), y: ay }, { x: cx(a), y: my }, { x: cx(b), y: my }, { x: cx(b), y: by }]); }
  if (hGap > 8) { const mx = (ax + bx) / 2; c.push([{ x: ax, y: cy(a) }, { x: mx, y: cy(a) }, { x: mx, y: cy(b) }, { x: bx, y: cy(b) }]); }
  // L shapes: leave vertically and enter from the side, or the other way round.
  if (hGap > 8 && (down ? cy(b) > a.y + a.h + 8 : cy(b) < a.y - 8)) c.push([{ x: cx(a), y: ay }, { x: cx(a), y: cy(b) }, { x: bx, y: cy(b) }]);
  if (vGap > 8 && (right ? cx(b) > a.x + a.w + 8 : cx(b) < a.x - 8)) c.push([{ x: ax, y: cy(a) }, { x: cx(b), y: cy(a) }, { x: cx(b), y: by }]);
  if (!c.length) c.push([{ x: cx(a), y: ay }, { x: cx(a), y: (ay + by) / 2 }, { x: cx(b), y: (ay + by) / 2 }, { x: cx(b), y: by }]);
  const hits = (pts: Pt[]) => obstacles.reduce((n, o) => n + (pts.slice(1).some((q, i) => crosses(pts[i], q, o)) ? 1 : 0), 0);
  const score = (pts: Pt[]) => hits(pts) * 1e6 + length(pts) + (pts.length - 2) * 40;
  return c.reduce((best, pts) => (score(pts) < score(best) ? pts : best));
}

/** The midpoint of a polyline (by length), where a label goes on a rerouted edge. */
export function midpoint(pts: Pt[]): Pt {
  const seg = pts.slice(1).map((p, i) => Math.hypot(p.x - pts[i].x, p.y - pts[i].y));
  let half = seg.reduce((a, b) => a + b, 0) / 2;
  for (let i = 0; i < seg.length; i++) {
    if (half <= seg[i] || i === seg.length - 1) {
      const t = seg[i] ? Math.min(1, half / seg[i]) : 0;
      return { x: pts[i].x + (pts[i + 1].x - pts[i].x) * t, y: pts[i].y + (pts[i + 1].y - pts[i].y) * t };
    }
    half -= seg[i];
  }
  return pts[0];
}

/**
 * The layout with some elements moved by the user: moved elements take their new place, boundaries grow
 * to keep their content, and edges touching anything that moved are rerouted.
 */
export function applyMoves(base: Layout, m: ArchModel, moved: Record<string, Pt>): Layout {
  if (!Object.keys(moved).length) return base;
  const nodes = new Map(base.nodes);
  for (const [id, p] of Object.entries(moved)) { const b = nodes.get(id); if (b) nodes.set(id, { ...b, x: p.x, y: p.y }); }

  const groups = new Map(base.groups);
  const changed = new Set(Object.keys(moved).filter((id) => nodes.has(id)));
  const pad = T.groupPad;
  // Innermost boundaries first, so outer ones see their grown children.
  const depth = (id?: string): number => (id ? 1 + depth(m.groups.find((g) => g.id === id)?.parent) : 0);
  for (const g of [...m.groups].sort((a, b) => depth(b.id) - depth(a.id))) {
    const own = groups.get(g.id);
    if (!own) continue;
    const kids = [...m.nodes.filter((n) => n.group === g.id).map((n) => n.id), ...m.groups.filter((x) => x.parent === g.id).map((x) => x.id)];
    if (!kids.some((k) => changed.has(k))) continue;
    const boxes = kids.map((k) => nodes.get(k) ?? groups.get(k)).filter((b): b is Box => !!b);
    if (!boxes.length) continue;
    const x0 = Math.min(...boxes.map((b) => b.x)) - pad.side, y0 = Math.min(...boxes.map((b) => b.y)) - pad.top;
    const x1 = Math.max(...boxes.map((b) => b.x + b.w)) + pad.side, y1 = Math.max(...boxes.map((b) => b.y + b.h)) + pad.bottom;
    groups.set(g.id, { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
    changed.add(g.id);
  }

  const edges = new Map(base.edges);
  const box = (id: string) => nodes.get(id) ?? groups.get(id);
  for (const e of m.edges) {
    if (!changed.has(e.from) && !changed.has(e.to)) continue;
    const a = box(e.from), b = box(e.to);
    if (!a || !b) continue;
    const obstacles = [...nodes].filter(([id]) => id !== e.from && id !== e.to).map(([, box]) => box);
    const points = elbow(a, b, obstacles);
    const old = base.edges.get(e.id)?.label;
    const mid = midpoint(points);
    edges.set(e.id, { points, label: old ? { ...old, x: mid.x - old.w / 2, y: mid.y - old.h / 2 } : undefined });
  }

  let w = base.w, h = base.h;
  for (const b of [...nodes.values(), ...groups.values()]) { w = Math.max(w, b.x + b.w + 24); h = Math.max(h, b.y + b.h + 24); }
  return { nodes, groups, edges, w, h };
}

/** An SVG path through orthogonal points with rounded corners. */
export function roundedPath(pts: Pt[], r = 7): string {
  if (pts.length < 2) return "";
  let d = `M${pts[0].x},${pts[0].y}`;
  for (let i = 1; i < pts.length - 1; i++) {
    const p = pts[i - 1], c = pts[i], n = pts[i + 1];
    const r1 = Math.min(r, Math.hypot(c.x - p.x, c.y - p.y) / 2, Math.hypot(n.x - c.x, n.y - c.y) / 2);
    const ax = c.x + Math.sign(p.x - c.x) * r1, ay = c.y + Math.sign(p.y - c.y) * r1;
    const bx = c.x + Math.sign(n.x - c.x) * r1, by = c.y + Math.sign(n.y - c.y) * r1;
    d += ` L${ax},${ay} Q${c.x},${c.y} ${bx},${by}`;
  }
  const last = pts[pts.length - 1];
  return `${d} L${last.x},${last.y}`;
}

