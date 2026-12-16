import { useEffect, useMemo, useRef, useState } from "react";
import type { MermaidDiagram } from "../../lib/ipc";
import { openFile } from "../../lib/actions";
import { Icon, cx, useMenu } from "../../ui";
import { useT } from "../../lib/i18n";
import { Canvas, type View } from "./Canvas";
import { KINDS, definitionLine, signature, type ArchModel, type ArchNode, type Dir, type Kind } from "./model";
import { T, applyMoves, layout, roundedPath, visible, type Box, type Layout, type Pt } from "./layout";

const DIR_LABEL: Record<Dir, string> = { TB: "Top → Bottom", LR: "Left → Right", BT: "Bottom → Top", RL: "Right → Left" };
const KIND_LABEL: Record<Kind, string> = {
  person: "Person", app: "App", service: "Service", database: "Database", queue: "Queue / Events",
  external: "External System", component: "Component", decision: "Decision",
};
const GROUP_TONES = 6;

interface Saved { sig: string; dir?: Dir; moved?: Record<string, Pt>; hiddenGroups?: string[]; hiddenKinds?: string[] }
const storageKey = (root: string, id: string) => `hearth.arch:${root}:${id}`;
function load(key: string, sig: string): Saved {
  try {
    const s = JSON.parse(localStorage.getItem(key) ?? "null") as Saved | null;
    // Element positions only fit the structure they were made for; view settings always carry over.
    if (s) return s.sig === sig ? s : { sig, dir: s.dir, hiddenGroups: s.hiddenGroups, hiddenKinds: s.hiddenKinds };
  } catch { /* corrupt entry: start over */ }
  return { sig };
}

/** A Mermaid flowchart drawn as an architecture diagram: typed elements, boundaries, movable boxes. */
export function FlowDiagram({ diagram, model, root }: { diagram: MermaidDiagram; model: ArchModel; root: string }) {
  const t = useT();
  const menu = useMenu();
  const sig = useMemo(() => signature(model), [model]);
  const key = storageKey(root, diagram.id);
  const [saved, setSaved] = useState<Saved>(() => load(key, sig));
  useEffect(() => setSaved(load(key, sig)), [key, sig]);
  const save = (patch: Partial<Saved>) =>
    setSaved((s) => {
      const next = { ...s, ...patch, sig };
      try { localStorage.setItem(key, JSON.stringify(next)); } catch { /* storage full: keep in memory */ }
      return next;
    });

  const dir = saved.dir ?? model.dir;
  const hiddenGroups = useMemo(() => new Set(saved.hiddenGroups ?? []), [saved.hiddenGroups]);
  const hiddenKinds = useMemo(() => new Set(saved.hiddenKinds ?? []), [saved.hiddenKinds]);
  const shown = useMemo(() => visible(model, hiddenGroups, hiddenKinds), [model, hiddenGroups, hiddenKinds]);

  const [base, setBase] = useState<Layout | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    layout(shown, dir).then((l) => alive && (setBase(l), setError(null)), (e) => alive && setError(String(e?.message ?? e)));
    return () => { alive = false; };
  }, [shown, dir]);

  // Positions while dragging live here; they are saved when the drag ends.
  const [live, setLive] = useState<Record<string, Pt> | null>(null);
  const moved = live ?? saved.moved ?? {};
  const lay = useMemo(() => (base ? applyMoves(base, shown, moved) : null), [base, shown, moved]);

  const [hover, setHover] = useState<string | null>(null);
  const [focus, setFocus] = useState<string | null>(null);
  const lit = focus ?? hover;
  const neighbours = useMemo(() => {
    if (!lit) return null;
    const s = new Set([lit]);
    for (const e of shown.edges) {
      if (e.from === lit) s.add(e.to);
      if (e.to === lit) s.add(e.from);
    }
    return s;
  }, [lit, shown]);

  const drag = useRef<{ ids: string[]; start: Pt; origin: Record<string, Pt>; k: number; moved: boolean; id: string } | null>(null);
  const startDrag = (e: React.PointerEvent, id: string, ids: string[], view: View) => {
    if (e.button !== 0 || !lay) return;
    e.stopPropagation();
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    const origin: Record<string, Pt> = {};
    for (const n of ids) { const b = lay.nodes.get(n); if (b) origin[n] = { x: b.x, y: b.y }; }
    drag.current = { ids, start: { x: e.clientX, y: e.clientY }, origin, k: view.k, moved: false, id };
  };
  const onDrag = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    const dx = (e.clientX - d.start.x) / d.k, dy = (e.clientY - d.start.y) / d.k;
    if (!d.moved && Math.hypot(dx, dy) * d.k < 3) return;
    d.moved = true;
    const next = { ...(saved.moved ?? {}) };
    for (const [n, o] of Object.entries(d.origin)) next[n] = { x: Math.round((o.x + dx) / 4) * 4, y: Math.round((o.y + dy) / 4) * 4 };
    setLive(next);
  };
  const endDrag = () => {
    const d = drag.current;
    drag.current = null;
    if (!d) return;
    if (d.moved && live) save({ moved: live });
    else if (!d.moved && !d.id.startsWith("group:")) setFocus((f) => (f === d.id ? null : d.id));
    setLive(null);
  };

  const openDefinition = (id: string) => {
    const i = definitionLine(diagram.source, id);
    openFile(diagram.file, i >= 0 ? diagram.line + 1 + i : diagram.line);
  };

  const descendants = (g: string): string[] => [
    ...shown.nodes.filter((n) => n.group === g).map((n) => n.id),
    ...shown.groups.filter((x) => x.parent === g).flatMap((x) => descendants(x.id)),
  ];

  const kindsPresent = KINDS.filter((k) => model.nodes.some((n) => n.kind === k));
  const hasMoves = Object.keys(saved.moved ?? {}).length > 0;

  const dirMenu = (e: React.MouseEvent) =>
    menu(e, (Object.keys(DIR_LABEL) as Dir[]).map((d) => ({
      label: t(DIR_LABEL[d]) + (d === model.dir ? ` (${t("source")})` : ""),
      checked: d === dir,
      run: () => save({ dir: d === model.dir ? undefined : d, moved: {} }),
    })));
  const groupMenu = (e: React.MouseEvent) =>
    menu(e, [
      { label: t("Show All"), disabled: !hiddenGroups.size, run: () => save({ hiddenGroups: [] }) },
      { separator: true },
      ...model.groups.map((g) => ({
        label: (g.parent ? "    " : "") + g.title,
        checked: !hiddenGroups.has(g.id),
        run: () => save({ hiddenGroups: hiddenGroups.has(g.id) ? [...hiddenGroups].filter((x) => x !== g.id) : [...hiddenGroups, g.id] }),
      })),
    ]);
  const toggleKind = (k: Kind) => save({ hiddenKinds: hiddenKinds.has(k) ? [...hiddenKinds].filter((x) => x !== k) : [...hiddenKinds, k] });

  if (error) return <div className="banner error"><Icon name="error" /><span className="grow mono small">{error}</span></div>;

  return (
    <div className="col fill" style={{ overflow: "hidden", minHeight: 0 }}>
      <div className="arch-toolbar">
        <span className="small subtle grow ellipsis" title={t("Drag boxes to arrange · click to focus · double-click to open the source")}>
          {diagram.file}:{diagram.line} · {t("Drag boxes to arrange · click to focus · double-click to open the source")}
        </span>
        {model.groups.length > 0 && (
          <button className={cx("arch-chip", hiddenGroups.size > 0 && "on")} onClick={groupMenu}>
            {hiddenGroups.size ? t("{n} of {m} boundaries").replace("{n}", String(model.groups.length - hiddenGroups.size)).replace("{m}", String(model.groups.length)) : t("All boundaries")}
            <Icon name="chevron-down" />
          </button>
        )}
        <button className="arch-chip" onClick={dirMenu}>{t(DIR_LABEL[dir])}<Icon name="chevron-down" /></button>
        <button className="arch-chip" disabled={!hasMoves} title={t("Discard moved elements and lay the diagram out again")} onClick={() => save({ moved: {} })}>
          {t("Auto Layout")}
        </button>
      </div>
      <Canvas
        size={base ? { w: base.w, h: base.h } : null}
        onBackground={() => setFocus(null)}
        overlay={
          <>
            <div className="arch-legend" onPointerDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
              {kindsPresent.map((k) => (
                <button key={k} className={cx("arch-legend-item", hiddenKinds.has(k) && "off")} data-kind={k}
                  title={hiddenKinds.has(k) ? t("Show") : t("Hide")} onClick={() => toggleKind(k)}>
                  <span className="arch-swatch" />{t(KIND_LABEL[k])}
                </button>
              ))}
            </div>
          </>
        }
      >
        {(view) => lay && (
          <svg className={cx("arch", neighbours && "has-focus")} width={lay.w} height={lay.h} viewBox={`0 0 ${lay.w} ${lay.h}`}
            onPointerMove={onDrag} onPointerUp={endDrag} onPointerCancel={endDrag}>
            <defs>
              {["", "-hi"].map((s) => (
                <marker key={s} id={`arch-arrow${s}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse" markerUnits="userSpaceOnUse">
                  <path d="M1,1 L9,5 L1,9 Z" className={`arch-arrowhead${s}`} />
                </marker>
              ))}
            </defs>

            {shown.groups.map((g) => {
              const b = lay.groups.get(g.id);
              if (!b) return null;
              return (
                <g key={g.id} className="arch-group" data-tone={g.tone % GROUP_TONES} data-kind={g.kind}>
                  <rect x={b.x} y={b.y} width={b.w} height={b.h} rx={10} />
                  <text x={b.x + 12} y={b.y + 18} className="arch-group-label"
                    onPointerDown={(e) => startDrag(e, `group:${g.id}`, descendants(g.id), view)}
                    onDoubleClick={(e) => { e.stopPropagation(); openDefinition(g.id); }}>
                    <tspan className="arch-group-kind">{t("Boundary").toUpperCase()}</tspan>
                    <tspan> · {g.title}</tspan>
                  </text>
                </g>
              );
            })}

            {shown.edges.map((e) => {
              const r = lay.edges.get(e.id);
              if (!r) return null;
              const hi = !!lit && (e.from === lit || e.to === lit);
              const dim = !!neighbours && !hi;
              const m = hi ? "url(#arch-arrow-hi)" : "url(#arch-arrow)";
              return (
                <g key={e.id} className={cx("arch-edge", hi && "hi", dim && "dim", e.dashed && "dashed", e.thick && "thick")}>
                  <path d={roundedPath(r.points)} markerEnd={e.head ? m : undefined} markerStart={e.tail ? m : undefined} />
                  {r.label && (
                    <g className="arch-edge-label">
                      <rect x={r.label.x} y={r.label.y} width={r.label.w} height={r.label.h} rx={4} />
                      {e.label.map((l, i) => (
                        <text key={i} x={r.label!.x + r.label!.w / 2} y={r.label!.y + 2 + T.label.line * (i + 0.5)} dominantBaseline="central" textAnchor="middle">{l}</text>
                      ))}
                    </g>
                  )}
                </g>
              );
            })}

            {shown.nodes.map((n) => {
              const b = lay.nodes.get(n.id);
              if (!b) return null;
              return (
                <g key={n.id} className={cx("arch-node", neighbours && !neighbours.has(n.id) && "dim", focus === n.id && "focus", drag.current?.ids.includes(n.id) && "dragging")}
                  data-kind={n.kind} transform={`translate(${b.x},${b.y})`}
                  onPointerDown={(e) => startDrag(e, n.id, [n.id], view)}
                  onPointerEnter={() => !drag.current && setHover(n.id)} onPointerLeave={() => setHover((h) => (h === n.id ? null : h))}
                  onDoubleClick={(e) => { e.stopPropagation(); openDefinition(n.id); }}>
                  <title>{[n.title, ...n.meta].join("\n")}</title>
                  <NodeShape n={n} b={b} />
                  <NodeText n={n} b={b} />
                </g>
              );
            })}
          </svg>
        )}
      </Canvas>
    </div>
  );
}

function NodeShape({ n, b }: { n: ArchNode; b: Box }) {
  const { w, h } = b;
  switch (n.kind) {
    case "database": {
      const c = T.cap;
      return (
        <g className="arch-shape">
          <path d={`M0,${c} A${w / 2},${c} 0 0 1 ${w},${c} V${h - c} A${w / 2},${c} 0 0 1 0,${h - c} Z`} />
          <path className="arch-shape-line" d={`M0,${c} A${w / 2},${c} 0 0 0 ${w},${c}`} fill="none" />
        </g>
      );
    }
    case "queue": {
      const c = T.queueCap;
      return (
        <g className="arch-shape">
          <path d={`M${c},0 H${w - c} A${c},${h / 2} 0 0 1 ${w - c},${h} H${c} A${c},${h / 2} 0 0 1 ${c},0 Z`} />
          <path className="arch-shape-line" d={`M${w - c},0 A${c},${h / 2} 0 0 0 ${w - c},${h}`} fill="none" />
        </g>
      );
    }
    case "decision": {
      const c = 14;
      return <polygon className="arch-shape" points={`${c},0 ${w - c},0 ${w},${h / 2} ${w - c},${h} ${c},${h} 0,${h / 2}`} />;
    }
    case "person":
      return (
        <g className="arch-shape">
          <rect width={w} height={h} rx={12} />
          <g className="arch-person" transform={`translate(${w / 2},${T.padY + 9})`}>
            <circle cy={-3} r={4} fill="none" />
            <path d="M-7,8 C-7,3 -4,1.5 0,1.5 C4,1.5 7,3 7,8" fill="none" />
          </g>
        </g>
      );
    default:
      return <rect className={cx("arch-shape", n.kind === "external" && "dashed")} width={w} height={h} rx={n.kind === "app" ? 6 : 8} />;
  }
}

function NodeText({ n, b }: { n: ArchNode; b: Box }) {
  const top = n.kind === "person" ? T.person : n.kind === "database" ? T.cap : 0;
  const block = T.title.line + n.meta.length * T.meta.line + (n.meta.length ? 2 : 0);
  const y0 = top + (b.h - top - (n.kind === "database" ? T.cap : 0) - block) / 2;
  return (
    <>
      <text className="arch-title" x={b.w / 2} y={y0 + T.title.line / 2} textAnchor="middle" dominantBaseline="central">{n.title}</text>
      {n.meta.map((m, i) => (
        <text key={i} className="arch-meta" x={b.w / 2} y={y0 + T.title.line + 2 + T.meta.line * (i + 0.5)} textAnchor="middle" dominantBaseline="central">{m}</text>
      ))}
    </>
  );
}
