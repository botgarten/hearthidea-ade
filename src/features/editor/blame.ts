// "Annotate with Git Blame": who last changed each line, in a gutter left of the line numbers.
import { Compartment, RangeSet, StateEffect, StateField, type Extension } from "@codemirror/state";
import { EditorView, GutterMarker, gutter } from "@codemirror/view";
import { api, type BlameLine } from "../../lib/ipc";
import { attempt, notify, openCommitDiff } from "../../lib/actions";
import { t } from "../../lib/i18n";

const day = (seconds: number) => new Date(seconds * 1000).toLocaleDateString([], { day: "2-digit", month: "2-digit", year: "2-digit" });

class BlameMarker extends GutterMarker {
  constructor(readonly b: BlameLine, readonly first: boolean) { super(); }
  eq(o: BlameMarker) { return o.b.hash === this.b.hash && o.first === this.first; }
  toDOM() {
    const d = document.createElement("div");
    const local = /^0+$/.test(this.b.hash);
    d.className = `cm-blame${this.first ? " first" : ""}${local ? " local" : ""}`;
    if (this.first) d.textContent = local ? t("Not committed") : `${day(this.b.time)} ${this.b.author}`;
    d.title = local ? t("Not committed") : `${this.b.hash} · ${this.b.author} · ${day(this.b.time)}\n${this.b.summary}`;
    return d;
  }
}

const setBlame = StateEffect.define<BlameLine[]>();
const field = StateField.define<RangeSet<BlameMarker>>({
  create: () => RangeSet.empty,
  update(value, tr) {
    value = value.map(tr.changes);
    for (const e of tr.effects) {
      if (!e.is(setBlame)) continue;
      const doc = tr.state.doc;
      const list = e.value.filter((b) => b.line >= 1 && b.line <= doc.lines).sort((a, b) => a.line - b.line);
      value = RangeSet.of(list.map((b, i) => new BlameMarker(b, list[i - 1]?.hash !== b.hash).range(doc.line(b.line).from)));
    }
    return value;
  },
});

export const blameConf = new Compartment();
const extension = (root: string): Extension => [
  field,
  gutter({
    class: "cm-gutter-blame",
    markers: (v) => v.state.field(field),
    domEventHandlers: {
      mousedown(view, block) {
        let hit: BlameLine | undefined;
        view.state.field(field).between(block.from, block.from, (_f, _t, m) => { hit = m.b; });
        if (!hit || /^0+$/.test(hit.hash)) return false;
        const { hash, summary } = hit;
        attempt(() => api.gitShow(root, hash)).then((d) => d && openCommitDiff(hash, `${hash} ${summary}`, d));
        return true;
      },
    },
  }),
];

export const blameShown = (view: EditorView) => view.state.field(field, false) !== undefined;

/** Loads the annotations for the file as it is on disk. */
export async function loadBlame(view: EditorView, root: string, path: string) {
  const doc = view.state.doc;
  const lines = await attempt(() => api.gitBlame(root, path));
  if (!lines || view.state.doc !== doc) return;
  if (!lines.length) {
    if (blameShown(view)) view.dispatch({ effects: blameConf.reconfigure([]) });
    return notify("info", t("No Git history for this file"), path);
  }
  if (!blameShown(view)) view.dispatch({ effects: blameConf.reconfigure(extension(root)) });
  view.dispatch({ effects: setBlame.of(lines) });
}
export const hideBlame = (view: EditorView) => view.dispatch({ effects: blameConf.reconfigure([]) });
