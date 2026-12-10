// Editor side of the debugger: the breakpoint gutter (click toggles, lines move with edits)
// and the highlight of the line the debugger is suspended at.
import { RangeSet, StateEffect, StateField, type Extension } from "@codemirror/state";
import { Decoration, EditorView, GutterMarker, gutter, type DecorationSet } from "@codemirror/view";
import { debugStore, setCondition, setFileBreakpoints, toggleBreakpoint, type Breakpoint } from "./debugState";
import { inputDialog } from "../../lib/prompt";
import { t } from "../../lib/i18n";

class BreakpointMarker extends GutterMarker {
  constructor(readonly state: "set" | "verified" | "unverified" | "muted" | "disabled", readonly condition?: string) {
    super();
  }
  eq(o: BreakpointMarker) {
    return o.state === this.state && o.condition === this.condition;
  }
  toDOM() {
    const d = document.createElement("div");
    d.className = `cm-bp ${this.state}${this.condition ? " conditional" : ""}`;
    d.title = this.state === "disabled" ? t("Disabled breakpoint") : this.condition ? `${t("Condition")}: ${this.condition}` : this.state === "unverified" ? t("Breakpoint not yet resolved in the running program") : t("Breakpoint");
    return d;
  }
}

const setBps = StateEffect.define<{ bps: Breakpoint[]; verified?: boolean[]; muted: boolean; active: boolean }>();
const bpField = StateField.define<RangeSet<BreakpointMarker>>({
  create: () => RangeSet.empty,
  update(value, tr) {
    value = value.map(tr.changes);
    for (const e of tr.effects) {
      if (!e.is(setBps)) continue;
      const doc = tr.state.doc;
      const { bps, verified, muted, active } = e.value;
      // `verified` lists the enabled breakpoints only (those the program got).
      let sent = 0;
      const marks = bps.map((b) => {
        const on = b.enabled !== false;
        const st = !on ? "disabled" : muted ? "muted" : !active ? "set" : verified?.[sent] ? "verified" : "unverified";
        if (on) sent++;
        return { b, st } as const;
      });
      value = RangeSet.of(
        marks.filter(({ b }) => b.line >= 1 && b.line <= doc.lines).map(({ b, st }) => new BreakpointMarker(st, b.condition).range(doc.line(b.line).from)),
        true,
      );
    }
    return value;
  },
});

const setExec = StateEffect.define<number | null>();
const execLine = Decoration.line({ class: "cm-debug-line" });
const execField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, tr) {
    value = value.map(tr.changes);
    for (const e of tr.effects) {
      if (e.is(setExec)) {
        const line = e.value;
        value = line && line <= tr.state.doc.lines ? Decoration.set([execLine.range(tr.state.doc.line(line).from)]) : Decoration.none;
      }
    }
    return value;
  },
  provide: (f) => EditorView.decorations.from(f),
});

/** Lines of the breakpoint markers as the editor has them now. */
function markerLines(view: EditorView): number[] {
  const lines: number[] = [];
  const it = view.state.field(bpField).iter();
  for (; it.value; it.next()) lines.push(view.state.doc.lineAt(it.from).number);
  return [...new Set(lines)];
}

/** The breakpoint gutter and execution-line highlight for a project-relative `path`. */
export function breakpointExtension(path: string): Extension {
  return [
    bpField,
    execField,
    gutter({
      class: "cm-gutter-bp",
      markers: (v) => v.state.field(bpField),
      initialSpacer: () => new BreakpointMarker("set"),
      domEventHandlers: {
        mousedown(view, block, e) {
          const ev = e as MouseEvent;
          if (ev.button !== 0) return false;
          const line = view.state.doc.lineAt(block.from).number;
          toggleBreakpoint(path, line);
          return true;
        },
        contextmenu(view, block, e) {
          const line = view.state.doc.lineAt(block.from).number;
          const bp = debugStore.get().breakpoints[path]?.find((b) => b.line === line);
          if (!bp) return false;
          e.preventDefault();
          inputDialog(`${t("Breakpoint Condition")} – ${t("line")} ${line}`, { label: t("Suspend only when this Java expression is true (empty = always)"), value: bp.condition ?? "", ok: t("Done") }).then((c) => {
            if (c !== null) setCondition(path, line, c);
          });
          return true;
        },
      },
    }),
    // Breakpoints follow their lines while typing; the store learns the new lines.
    EditorView.updateListener.of((u) => {
      if (!u.docChanged) return;
      const before = debugStore.get().breakpoints[path]?.map((b) => b.line) ?? [];
      const now = markerLines(u.view);
      if (before.length !== now.length || before.some((l, i) => l !== now[i])) {
        queueMicrotask(() => setFileBreakpoints(path, now));
      }
    }),
  ];
}

/** Keeps an editor's markers and execution line in sync with the debugger. Returns cleanup. */
export function bindBreakpoints(view: EditorView, path: string): () => void {
  let last: unknown[] = [];
  const sync = () => {
    const s = debugStore.get();
    const bps = s.breakpoints[path] ?? [];
    const verified = s.verified[path];
    const active = !!s.session && s.session.status !== "ended";
    const exec = s.location?.path === path ? s.location.line : null;
    const next = [bps, verified, s.muted, active, exec];
    if (next.every((x, i) => x === last[i])) return;
    const execChanged = exec !== last[4];
    last = next;
    view.dispatch({
      effects: [
        setBps.of({ bps, verified, muted: s.muted, active }),
        setExec.of(exec),
        ...(execChanged && exec ? [EditorView.scrollIntoView(view.state.doc.line(Math.min(exec, view.state.doc.lines)).from, { y: "center" })] : []),
      ],
    });
  };
  sync();
  return debugStore.subscribe(sync);
}
