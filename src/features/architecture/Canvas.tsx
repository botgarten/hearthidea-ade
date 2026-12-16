import { useEffect, useRef, useState, type ReactNode } from "react";
import { IconButton } from "../../ui";
import { useT } from "../../lib/i18n";

export interface View { x: number; y: number; k: number }
const MIN_ZOOM = 0.1, MAX_ZOOM = 8;
const clamp = (k: number) => Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, k));

/**
 * A pan & zoom canvas: drag or scroll to move, ⌘/pinch-scroll to zoom, double-click to fit.
 * `size` is the content's natural size; the canvas re-fits when it changes until the user moves the view.
 * Elements that handle their own pointer gestures stop propagation of `pointerdown`.
 */
export function Canvas({ size, children, overlay, onBackground }: {
  size: { w: number; h: number } | null;
  children: (view: View) => ReactNode;
  overlay?: ReactNode;
  /** A click on empty canvas (not a drag). */
  onBackground?: () => void;
}) {
  const t = useT();
  const host = useRef<HTMLDivElement>(null);
  const sizeRef = useRef(size);
  sizeRef.current = size;
  /** The user moved the view; resizing no longer re-fits. */
  const touched = useRef(false);
  const [view, setView] = useState<View>({ x: 0, y: 0, k: 1 });

  const fit = () => {
    const r = host.current?.getBoundingClientRect();
    const s = sizeRef.current;
    if (!r || !s?.w || !s.h) return;
    const k = clamp(Math.min((r.width - 32) / s.w, (r.height - 32) / s.h, 1.5));
    touched.current = false;
    setView({ k, x: (r.width - s.w * k) / 2, y: (r.height - s.h * k) / 2 });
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

  // Fit whenever new content arrives, unless the user has taken over the view.
  const sizeKey = size ? `${Math.round(size.w)}x${Math.round(size.h)}` : "";
  const first = useRef(true);
  useEffect(() => {
    if (!size) return;
    if (first.current || !touched.current) fit();
    first.current = false;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sizeKey]);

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

  const drag = useRef<{ id: number; x: number; y: number; moved: boolean } | null>(null);
  const onPointerDown = (e: React.PointerEvent) => {
    if (e.button !== 0 && e.button !== 1) return;
    host.current?.focus();
    host.current?.setPointerCapture(e.pointerId);
    drag.current = { id: e.pointerId, x: e.clientX, y: e.clientY, moved: false };
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d || d.id !== e.pointerId) return;
    if (Math.abs(e.clientX - d.x) + Math.abs(e.clientY - d.y) > 0) d.moved = true;
    pan(e.clientX - d.x, e.clientY - d.y);
    d.x = e.clientX;
    d.y = e.clientY;
  };
  const endDrag = (e: React.PointerEvent) => {
    const d = drag.current;
    drag.current = null;
    if (d && !d.moved && e.type === "pointerup") onBackground?.();
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    const step = e.shiftKey ? 200 : 60;
    const keys: Record<string, () => void> = {
      "+": () => zoomAt(1.25), "=": () => zoomAt(1.25), "-": () => zoomAt(0.8), "0": fit, "1": actualSize,
      ArrowLeft: () => pan(step, 0), ArrowRight: () => pan(-step, 0), ArrowUp: () => pan(0, step), ArrowDown: () => pan(0, -step),
      Escape: () => onBackground?.(),
    };
    const f = keys[e.key];
    if (f && !e.metaKey && !e.ctrlKey && !e.altKey) { e.preventDefault(); f(); }
  };

  return (
    <div ref={host} className="mermaid-canvas" tabIndex={0}
      onPointerDown={onPointerDown} onPointerMove={onPointerMove} onPointerUp={endDrag} onPointerCancel={endDrag}
      onDoubleClick={fit} onKeyDown={onKeyDown}>
      <div className="mermaid-stage" style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.k})` }}>
        {children(view)}
      </div>
      {overlay}
      <div className="mermaid-zoom" onPointerDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
        <IconButton icon="zoom-out" title={t("Zoom Out")} shortcut="-" onClick={() => zoomAt(0.8)} />
        <button className="mermaid-zoom-level" title={t("Actual Size")} onClick={actualSize}>{Math.round(view.k * 100)}%</button>
        <IconButton icon="zoom-in" title={t("Zoom In")} shortcut="+" onClick={() => zoomAt(1.25)} />
        <IconButton icon="actual-zoom" title={t("Fit to Window")} shortcut="0" onClick={fit} />
      </div>
    </div>
  );
}
