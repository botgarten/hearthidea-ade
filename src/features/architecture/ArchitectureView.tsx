import { useEffect, useRef, useState } from "react";
import { api, type MermaidDiagram } from "../../lib/ipc";
import { useStore } from "../../lib/store";
import { onFiles, openFile, sendToAgent } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton } from "../../ui";
import { useT } from "../../lib/i18n";
import { resolveTheme } from "../../lib/themes";

let seq = 0;

interface View { x: number; y: number; k: number }
const MIN_ZOOM = 0.1, MAX_ZOOM = 8;
const clamp = (k: number) => Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, k));

/** A Mermaid diagram on a pan & zoom canvas: drag or scroll to move, ⌘/pinch-scroll to zoom. */
function Diagram({ source, dark }: { source: string; dark: boolean }) {
  const t = useT();
  const host = useRef<HTMLDivElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const size = useRef({ w: 0, h: 0 });
  /** The user moved the view; resizing no longer re-fits. */
  const touched = useRef(false);
  const [view, setView] = useState<View>({ x: 0, y: 0, k: 1 });
  const [error, setError] = useState<string | null>(null);

  const fit = () => {
    const r = host.current?.getBoundingClientRect();
    const { w, h } = size.current;
    if (!r || !w || !h) return;
    const k = clamp(Math.min((r.width - 32) / w, (r.height - 32) / h, 1.5));
    touched.current = false;
    setView({ k, x: (r.width - w * k) / 2, y: (r.height - h * k) / 2 });
  };
  const zoomAt = (factor: number, cx?: number, cy?: number) => {
    const r = host.current?.getBoundingClientRect();
    if (!r) return;
    const px = cx ?? r.width / 2, py = cy ?? r.height / 2;
    touched.current = true;
    setView((v) => {
      const k = clamp(v.k * factor);
      return { k, x: px - ((px - v.x) * k) / v.k, y: py - ((py - v.y) * k) / v.k };
    });
  };
  const actualSize = () => {
    const r = host.current?.getBoundingClientRect();
    if (!r) return;
    touched.current = true;
    setView((v) => {
      const cx = r.width / 2, cy = r.height / 2;
      return { k: 1, x: cx - (cx - v.x) / v.k, y: cy - (cy - v.y) / v.k };
    });
  };
  const pan = (dx: number, dy: number) => {
    touched.current = true;
    setView((v) => ({ ...v, x: v.x + dx, y: v.y + dy }));
  };

  useEffect(() => {
    let alive = true;
    (async () => {
      const mermaid = (await import("mermaid")).default;
      mermaid.initialize({ startOnLoad: false, theme: dark ? "dark" : "default", securityLevel: "strict", fontFamily: "Inter Variable, Inter, sans-serif" });
      try {
        const { svg } = await mermaid.render(`mmd-${++seq}`, source);
        if (!alive || !stage.current) return;
        stage.current.innerHTML = svg;
        setError(null);
        const el = stage.current.querySelector("svg");
        if (el) {
          // Mermaid sizes the SVG to its container; draw it at its natural size and scale the stage.
          const vb = el.viewBox.baseVal;
          const w = vb?.width || el.getBoundingClientRect().width, h = vb?.height || el.getBoundingClientRect().height;
          el.style.maxWidth = "none";
          el.setAttribute("width", String(w));
          el.setAttribute("height", String(h));
          size.current = { w, h };
        }
        fit();
      } catch (e) {
        if (alive) setError(String((e as Error).message ?? e));
      }
    })();
    return () => { alive = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [source, dark]);

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const local = (e: { clientX: number; clientY: number }) => {
      const r = el.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top] as const;
    };
    // Trackpad pinch arrives as ⌃-wheel; ⌘-wheel zooms too; plain scrolling pans.
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      if (e.ctrlKey || e.metaKey) {
        const [x, y] = local(e);
        zoomAt(Math.exp(-e.deltaY * (e.ctrlKey && !e.metaKey ? 0.01 : 0.002)), x, y);
      } else {
        pan(-e.deltaX, -e.deltaY);
      }
    };
    // WebKit's native pinch gesture (WKWebView).
    let lastScale = 1;
    const onGestureStart = (e: Event) => { e.preventDefault(); lastScale = 1; };
    const onGestureChange = (e: Event) => {
      e.preventDefault();
      const g = e as Event & { scale: number; clientX: number; clientY: number };
      const [x, y] = local(g);
      zoomAt(g.scale / lastScale, x, y);
      lastScale = g.scale;
    };
    const ro = new ResizeObserver(() => !touched.current && fit());
    ro.observe(el);
    el.addEventListener("wheel", onWheel, { passive: false });
    el.addEventListener("gesturestart", onGestureStart);
    el.addEventListener("gesturechange", onGestureChange);
    return () => {
      ro.disconnect();
      el.removeEventListener("wheel", onWheel);
      el.removeEventListener("gesturestart", onGestureStart);
      el.removeEventListener("gesturechange", onGestureChange);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const drag = useRef<{ id: number; x: number; y: number } | null>(null);
  const onPointerDown = (e: React.PointerEvent) => {
    if (e.button !== 0 && e.button !== 1) return;
    host.current?.focus();
    host.current?.setPointerCapture(e.pointerId);
    drag.current = { id: e.pointerId, x: e.clientX, y: e.clientY };
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d || d.id !== e.pointerId) return;
    pan(e.clientX - d.x, e.clientY - d.y);
    d.x = e.clientX;
    d.y = e.clientY;
  };
  const endDrag = () => { drag.current = null; };
  const onKeyDown = (e: React.KeyboardEvent) => {
    const step = e.shiftKey ? 200 : 60;
    const keys: Record<string, () => void> = {
      "+": () => zoomAt(1.25), "=": () => zoomAt(1.25), "-": () => zoomAt(0.8), "0": fit, "1": actualSize,
      ArrowLeft: () => pan(step, 0), ArrowRight: () => pan(-step, 0), ArrowUp: () => pan(0, step), ArrowDown: () => pan(0, -step),
    };
    const f = keys[e.key];
    if (f && !e.metaKey && !e.ctrlKey && !e.altKey) { e.preventDefault(); f(); }
  };

  if (error) return <div className="banner error"><Icon name="error" /><span className="grow mono small">{error}</span></div>;
  return (
    <div ref={host} className="mermaid-canvas" tabIndex={0}
      onPointerDown={onPointerDown} onPointerMove={onPointerMove} onPointerUp={endDrag} onPointerCancel={endDrag}
      onDoubleClick={fit} onKeyDown={onKeyDown}>
      <div ref={stage} className="mermaid-stage" style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.k})` }} />
      <div className="mermaid-zoom" onPointerDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
        <IconButton icon="zoom-out" title={t("Zoom Out")} shortcut="-" onClick={() => zoomAt(0.8)} />
        <button className="mermaid-zoom-level" title={t("Actual Size")} onClick={actualSize}>{Math.round(view.k * 100)}%</button>
        <IconButton icon="zoom-in" title={t("Zoom In")} shortcut="+" onClick={() => zoomAt(1.25)} />
        <IconButton icon="actual-zoom" title={t("Fit to Window")} shortcut="0" onClick={fit} />
      </div>
    </div>
  );
}

/** Architecture tool window: Mermaid diagrams found in the project's Markdown, rendered live. */
export default function ArchitectureView() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const theme = useStore((s) => s.prefs.theme);
  const dark = resolveTheme(theme).dark;
  const [diagrams, setDiagrams] = useState<MermaidDiagram[] | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const load = () => api.mermaid(root).then(setDiagrams).catch(() => setDiagrams([]));
  useEffect(() => {
    load();
    return onFiles((p) => p.some((x) => /\.(md|mmd|mermaid)$/i.test(x)) && load());
  }, [root]);
  const current = diagrams?.find((d) => d.id === sel) ?? diagrams?.[0];
  return (
    <ToolWindow
      id="architecture"
      title={t("Architecture")}
      tabs={diagrams?.length ? { items: diagrams.map((d) => ({ id: d.id, label: d.title })), value: current?.id ?? null, onChange: setSel } : undefined}
      actions={
        <>
          <IconButton icon="edit" title={t("Edit Source")} disabled={!current} onClick={() => current && openFile(current.file, current.line)} />
          <IconButton icon="ai" title={t("Ask Agent to Update Architecture Diagrams")} onClick={() => sendToAgent("Update the Mermaid architecture diagrams in docs/architecture.md so they match the current code (components, dependencies, data flow). Create the file if it doesn't exist.")} />
          <IconButton icon="refresh" title={t("Refresh")} onClick={load} />
        </>
      }
    >
      {diagrams && !diagrams.length ? (
        <Empty title={t("No diagrams")}>
          <span className="subtle">{t("Mermaid blocks in Markdown files appear here.")}</span>
          <button className="btn" style={{ marginTop: 8 }} onClick={() => sendToAgent("Document the architecture of this project in docs/architecture.md with Mermaid diagrams (components, dependencies, main data flows).")}>{t("Let the Agent Draw One")}</button>
        </Empty>
      ) : current ? (
        <div className="col fill" style={{ overflow: "hidden", minHeight: 0 }}>
          <div className="small subtle" style={{ padding: "4px 12px" }}>{current.file}:{current.line} · {current.kind} · {t("Drag to move, ⌘-scroll or pinch to zoom, double-click to fit")}</div>
          <Diagram key={current.id} source={current.source} dark={dark} />
        </div>
      ) : null}
    </ToolWindow>
  );
}
