import {
  createContext, useCallback, useContext, useEffect, useLayoutEffect, useRef, useState,
  type ButtonHTMLAttributes, type CSSProperties, type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { Icon, type IconName } from "./Icon";
import { kbd } from "../lib/platform";

export { Icon, fileIcon, agentIcon, type IconName } from "./Icon";

export function cx(...c: (string | false | null | undefined)[]) {
  return c.filter(Boolean).join(" ");
}

type BtnProps = ButtonHTMLAttributes<HTMLButtonElement> & { variant?: "primary" | "secondary" | "ghost" | "danger"; small?: boolean; icon?: IconName };
export function Button({ variant = "secondary", small, icon, className, children, ...rest }: BtnProps) {
  return (
    <button type="button" className={cx("btn", variant, small && "small", className)} {...rest}>
      {icon && <Icon name={icon} />}
      {children}
    </button>
  );
}

type IBProps = Omit<ButtonHTMLAttributes<HTMLButtonElement>, "title"> & {
  icon: IconName;
  title: string;
  shortcut?: string;
  size?: "small" | "normal" | "large";
  tone?: "danger" | "accent" | "success";
  pressed?: boolean;
  iconSize?: number;
};
export function IconButton({ icon, title, shortcut, size = "normal", tone, pressed, className, iconSize, ...rest }: IBProps) {
  return (
    <button
      type="button"
      className={cx("ib", size !== "normal" && size, tone, className)}
      title={shortcut ? `${title} (${kbd(shortcut)})` : title}
      aria-label={title}
      aria-pressed={pressed}
      {...rest}
    >
      <Icon name={icon} size={iconSize ?? 16} />
    </button>
  );
}

export function Sep() {
  return <span className="sep" />;
}

export function Check({ on, mixed, onChange, label, disabled }: { on: boolean; mixed?: boolean; onChange?: (v: boolean) => void; label?: ReactNode; disabled?: boolean }) {
  const box = (
    <span
      role="checkbox"
      aria-checked={mixed ? "mixed" : on}
      aria-disabled={disabled}
      tabIndex={0}
      className={cx("check", on && "on", mixed && "mixed")}
      onClick={(e) => {
        e.stopPropagation();
        if (!disabled) onChange?.(!on);
      }}
      onKeyDown={(e) => {
        if (e.key === " " && !disabled) {
          e.preventDefault();
          onChange?.(!on);
        }
      }}
    >
      {(on || mixed) && (
        <svg viewBox="0 0 10 10" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round">
          {mixed ? <path d="M2.5 5h5" /> : <path d="M2 5.2 4.2 7.3 8 2.8" />}
        </svg>
      )}
    </span>
  );
  if (!label) return box;
  return (
    <label className="row-check" onClick={() => !disabled && onChange?.(!on)}>
      {box}
      <span>{label}</span>
    </label>
  );
}

export function Toggle({ on, onChange, label }: { on: boolean; onChange: (v: boolean) => void; label?: ReactNode }) {
  return (
    <label className="row-check" onClick={() => onChange(!on)}>
      <span role="switch" aria-checked={on} tabIndex={0} className={cx("toggle", on && "on")} />
      {label && <span>{label}</span>}
    </label>
  );
}

export function SearchField({ value, onChange, placeholder, autoFocus, onKeyDown, right }: {
  value: string; onChange: (v: string) => void; placeholder?: string; autoFocus?: boolean;
  onKeyDown?: (e: React.KeyboardEvent<HTMLInputElement>) => void; right?: ReactNode;
}) {
  return (
    <div className="search-field">
      <Icon name="search" />
      <input value={value} placeholder={placeholder} autoFocus={autoFocus} spellCheck={false} onChange={(e) => onChange(e.target.value)} onKeyDown={onKeyDown} />
      {value && <IconButton icon="close" title="Clear" size="small" onClick={() => onChange("")} />}
      {right}
    </div>
  );
}

export function Empty({ title, children }: { title?: ReactNode; children?: ReactNode }) {
  return (
    <div className="empty">
      {title && <div className="empty-title">{title}</div>}
      {children}
    </div>
  );
}

/** Lets a plain mouse wheel scroll an overflowing tab strip sideways, also over the rest of its header. */
function useWheelScroll() {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = ref.current!;
    const area = el.closest<HTMLElement>(".tw-header, .editor-tabs") ?? el;
    const wheel = (e: WheelEvent) => {
      // Sideways gestures over the strip (trackpad, ⇧ + wheel) scroll natively; ⌃ is pinch zoom.
      if (e.ctrlKey || Math.abs(e.deltaX) >= Math.abs(e.deltaY) || el.scrollWidth <= el.clientWidth) return;
      e.preventDefault();
      el.scrollLeft += e.deltaY * (e.deltaMode === WheelEvent.DOM_DELTA_LINE ? 20 : e.deltaMode === WheelEvent.DOM_DELTA_PAGE ? el.clientWidth : 1);
    };
    area.addEventListener("wheel", wheel, { passive: false });
    return () => area.removeEventListener("wheel", wheel);
  }, []);
  return ref;
}

export function Tabs<T extends string>({ items, value, onChange, onClose, onDoubleClick, extra }: {
  items: { id: T; label: ReactNode; icon?: IconName; badge?: ReactNode; closable?: boolean; title?: string; modified?: boolean; className?: string }[];
  value: T | null;
  onChange: (id: T) => void;
  onClose?: (id: T) => void;
  onDoubleClick?: (id: T) => void;
  extra?: ReactNode;
}) {
  const ref = useWheelScroll();
  return (
    <div ref={ref} className="tabs" role="tablist">
      {items.map((t) => (
        <div
          key={t.id}
          role="tab"
          aria-selected={t.id === value}
          title={t.title}
          className={cx("tab", t.id === value && "selected", t.modified && "modified", t.className)}
          onMouseDown={(e) => {
            if (e.button === 1 && t.closable && onClose) {
              e.preventDefault();
              onClose(t.id);
            }
          }}
          onClick={() => onChange(t.id)}
          onDoubleClick={onDoubleClick && (() => onDoubleClick(t.id))}
        >
          {t.icon && <Icon name={t.icon} />}
          <span className="tab-label">{t.label}</span>
          {t.badge}
          {t.closable && onClose && (
            <span
              className="tab-close"
              title="Close"
              onClick={(e) => {
                e.stopPropagation();
                onClose(t.id);
              }}
            >
              <Icon name="close" size={14} />
            </span>
          )}
        </div>
      ))}
      {extra}
    </div>
  );
}

/** Two panes with a draggable 1px divider (IntelliJ's OnePixelSplitter). */
export function Split({ dir = "h", initial, min = 120, storageKey, children }: {
  dir?: "h" | "v"; initial: number; min?: number; storageKey?: string; children: [ReactNode, ReactNode];
}) {
  const [size, setSize] = useState<number>(() => {
    const s = storageKey ? Number(localStorage.getItem(`split:${storageKey}`)) : 0;
    return s > 0 ? s : initial;
  });
  const ref = useRef<HTMLDivElement>(null);
  const start = (e: React.MouseEvent) => {
    e.preventDefault();
    const box = ref.current!.getBoundingClientRect();
    const move = (ev: MouseEvent) => {
      const total = dir === "h" ? box.width : box.height;
      const pos = dir === "h" ? ev.clientX - box.left : ev.clientY - box.top;
      const v = Math.max(min, Math.min(total - min, pos));
      setSize(v);
      if (storageKey) localStorage.setItem(`split:${storageKey}`, String(Math.round(v)));
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      document.body.style.cursor = "";
    };
    document.body.style.cursor = dir === "h" ? "col-resize" : "row-resize";
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };
  const first: CSSProperties = dir === "h" ? { width: size, flex: "none" } : { height: size, flex: "none" };
  return (
    <div ref={ref} className={cx("split", dir)}>
      <div className="pane" style={first}>{children[0]}</div>
      <div className="splitter" onMouseDown={start} />
      <div className="pane" style={{ flex: 1 }}>{children[1]}</div>
    </div>
  );
}

// ---------- Popups and menus ----------

export interface MenuItem {
  label?: string;
  icon?: IconName;
  shortcut?: string;
  disabled?: boolean;
  danger?: boolean;
  separator?: boolean;
  header?: string;
  /** Shows a checkmark instead of the icon (radio/toggle items). */
  checked?: boolean;
  /** Opens a submenu on hover. */
  children?: MenuItem[];
  run?: () => void;
}

interface PopupState {
  x: number;
  y: number;
  content: ReactNode | ((close: () => void) => ReactNode);
  minWidth?: number;
}
const PopupCtx = createContext<{ open: (p: PopupState) => void; close: () => void }>({ open: () => {}, close: () => {} });

export function PopupHost({ children }: { children: ReactNode }) {
  const [popup, setPopup] = useState<PopupState | null>(null);
  const close = useCallback(() => setPopup(null), []);
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  useLayoutEffect(() => {
    if (!popup || !ref.current) return setPos(null);
    const r = ref.current.getBoundingClientRect();
    const left = Math.max(4, Math.min(popup.x, window.innerWidth - r.width - 4));
    const top = popup.y + r.height > window.innerHeight - 4 ? Math.max(4, popup.y - r.height) : popup.y;
    setPos({ left, top });
  }, [popup]);
  useEffect(() => {
    if (!popup) return;
    const key = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, [popup, close]);
  return (
    <PopupCtx.Provider value={{ open: setPopup, close }}>
      {children}
      {popup &&
        createPortal(
          <>
            <div className="popup-layer" onMouseDown={close} onContextMenu={(e) => { e.preventDefault(); close(); }} />
            <div ref={ref} className="popup" style={{ left: pos?.left ?? popup.x, top: pos?.top ?? popup.y, minWidth: popup.minWidth, visibility: pos ? "visible" : "hidden" }}>
              {typeof popup.content === "function" ? popup.content(close) : popup.content}
            </div>
          </>,
          document.body,
        )}
    </PopupCtx.Provider>
  );
}

export function usePopup() {
  return useContext(PopupCtx);
}

export function MenuList({ items, close }: { items: MenuItem[]; close: () => void }) {
  const [sub, setSub] = useState<{ i: number; top: number; left: number; flip: boolean } | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const hover = (i: number, el: HTMLElement) => {
    window.clearTimeout(timer.current);
    if (!items[i].children) {
      timer.current = window.setTimeout(() => setSub(null), 120);
      return;
    }
    const r = el.getBoundingClientRect();
    setSub({ i, top: r.top - 5, left: r.right + 2, flip: r.right + 240 > window.innerWidth });
  };
  return (
    <div role="menu">
      {items.map((it, i) =>
        it.separator ? (
          <div key={i} className="menu-sep" />
        ) : it.header ? (
          <div key={i} className="menu-header">{it.header}</div>
        ) : (
          <div
            key={i}
            role="menuitem"
            aria-haspopup={it.children ? "menu" : undefined}
            className={cx("menu-item", it.disabled && "disabled", sub?.i === i && "active")}
            style={it.danger ? { color: "var(--danger)" } : undefined}
            onMouseEnter={(e) => hover(i, e.currentTarget)}
            onClick={(e) => {
              if (it.disabled) return;
              if (it.children) return hover(i, e.currentTarget);
              close();
              it.run?.();
            }}
          >
            {it.checked ? <Icon name="checkmark" /> : it.icon ? <Icon name={it.icon} /> : <span style={{ width: 16 }} />}
            <span>{it.label}</span>
            {it.shortcut && <span className="menu-shortcut">{kbd(it.shortcut)}</span>}
            {it.children && <Icon name="chevron-right" className="menu-arrow" />}
          </div>
        ),
      )}
      {sub && items[sub.i]?.children && (
        <div
          className="popup submenu"
          style={{ top: sub.top, ...(sub.flip ? { right: window.innerWidth - sub.left + 4 } : { left: sub.left }) }}
          onMouseEnter={() => window.clearTimeout(timer.current)}
        >
          <MenuList items={items[sub.i].children!} close={close} />
        </div>
      )}
    </div>
  );
}

/** Context menu / dropdown helper. */
export function useMenu() {
  const { open } = usePopup();
  return useCallback(
    (e: { clientX: number; clientY: number; currentTarget?: EventTarget | null } | DOMRect, items: MenuItem[]) => {
      let x: number, y: number;
      if ("clientX" in e) {
        const el = e.currentTarget as HTMLElement | null;
        if (el && el.getBoundingClientRect && (e as MouseEvent).type === "click") {
          const r = el.getBoundingClientRect();
          x = r.left;
          y = r.bottom + 2;
        } else {
          x = e.clientX;
          y = e.clientY;
        }
      } else {
        x = e.left;
        y = e.bottom + 2;
      }
      open({ x, y, content: (close) => <MenuList items={items} close={close} /> });
    },
    [open],
  );
}

// ---------- Dialogs ----------

const dialogStack: symbol[] = [];

export function Dialog({ title, children, footer, onClose, className, width, bodyClassName }: {
  title: ReactNode; children: ReactNode; footer?: ReactNode; onClose: () => void; className?: string; width?: number; bodyClassName?: string;
}) {
  const prev = useRef<Element | null>(document.activeElement);
  const id = useRef(Symbol("dialog"));
  useEffect(() => {
    const me = id.current;
    dialogStack.push(me);
    return () => { dialogStack.splice(dialogStack.indexOf(me), 1); };
  }, []);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      // Only the topmost dialog reacts (an input dialog above Settings closes alone).
      if (e.key === "Escape" && dialogStack[dialogStack.length - 1] === id.current && !document.querySelector(".popup")) {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", key);
    const p = prev.current;
    return () => {
      window.removeEventListener("keydown", key);
      (p as HTMLElement | null)?.focus?.();
    };
  }, [onClose]);
  return createPortal(
    <div className="modal-layer">
      <div className={cx("dialog", className)} role="dialog" aria-modal="true" style={width ? { width } : undefined}>
        <div className="dialog-title">
          <span className="grow ellipsis">{title}</span>
          <IconButton icon="close" title="Close" onClick={onClose} />
        </div>
        <div className={cx("dialog-body", bodyClassName)}>{children}</div>
        {footer && <div className="dialog-footer">{footer}</div>}
      </div>
    </div>,
    document.body,
  );
}

