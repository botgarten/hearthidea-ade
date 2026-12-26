import { useEffect, useRef, useState } from "react";
import { EditorState, Compartment, RangeSet, StateField, StateEffect, type Extension } from "@codemirror/state";
import {
  EditorView, keymap, lineNumbers, highlightActiveLine, highlightActiveLineGutter, drawSelection,
  dropCursor, rectangularSelection, crosshairCursor, highlightSpecialChars, highlightWhitespace, gutter, GutterMarker,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { bracketMatching, foldGutter, foldKeymap, indentOnInput, indentUnit } from "@codemirror/language";
import { closeBrackets, closeBracketsKeymap, completionKeymap } from "@codemirror/autocomplete";
import { searchKeymap, highlightSelectionMatches } from "@codemirror/search";
import { api, type FileContent } from "../../lib/ipc";
import { get, set, useStore, type Prefs } from "../../lib/store";
import { attempt, fail, notify, onFiles, onReveal, openFile, pinTab, reveal, showToolWindow, refreshGit } from "../../lib/actions";
import { languageFor } from "./languages";
import { lineForTop, readAnchors, renderMarkdown, topForLine, type Anchor } from "./mdSync";
import { intellijHighlight } from "./theme";
import { lineMarks } from "./lineMarks";
import { completion, lspSaved } from "./lsp";
import { definition, editors, formatFile, lspHover, renameSymbol } from "./lspFeatures";
import { blameConf, blameShown, hideBlame, loadBlame } from "./blame";
import { onEditorCommand } from "./editorCommands";
import { Empty, IconButton, useMenu } from "../../ui";
import { bindBreakpoints, breakpointExtension } from "../debug/breakpointGutter";
import { loadBreakpoints } from "../debug/debugState";
import { t } from "../../lib/i18n";
import { findUsagesOf } from "../find/findActions";

/** Editor options from Settings → Editor, applied live through a compartment. */
const viewConf = new Compartment();
function viewOptions(p: Prefs, gutterMenu: (e: MouseEvent) => void): Extension {
  return [
    p.lineNumbers ? lineNumbers({ domEventHandlers: { contextmenu: (_v, _l, e) => { e.preventDefault(); gutterMenu(e as MouseEvent); return true; } } }) : [],
    p.highlightLine ? [highlightActiveLine(), highlightActiveLineGutter()] : [],
    p.wordWrap ? EditorView.lineWrapping : [],
    p.showWhitespace ? highlightWhitespace() : [],
    EditorState.tabSize.of(p.tabSize),
    indentUnit.of(" ".repeat(p.tabSize)),
  ];
}

// ---------- VCS gutter (changes against HEAD) ----------

class Mark extends GutterMarker {
  constructor(readonly kind: "added" | "modified" | "deleted") {
    super();
  }
  toDOM() {
    const d = document.createElement("div");
    d.className = `cm-vcs-mark ${this.kind}`;
    return d;
  }
}
const setMarks = StateEffect.define<{ line: number; kind: Mark["kind"] }[]>();
const marksField = StateField.define<RangeSet<GutterMarker>>({
  create: () => RangeSet.empty,
  update(value, tr) {
    value = value.map(tr.changes);
    for (const e of tr.effects) {
      if (e.is(setMarks)) {
        const doc = tr.state.doc;
        const ranges = e.value
          .filter((m) => m.line >= 1 && m.line <= doc.lines)
          .map((m) => new Mark(m.kind).range(doc.line(m.line).from));
        value = RangeSet.of(ranges, true);
      }
    }
    return value;
  },
});
const vcsGutter: Extension = [marksField, gutter({ class: "cm-gutter-vcs", markers: (v) => v.state.field(marksField) })];


// ---------- Identifier at a position (Go to Declaration / Find Usages) ----------

function wordAt(view: EditorView, pos: number): { word: string; qualifier?: string } | null {
  const line = view.state.doc.lineAt(pos);
  const text = line.text;
  let s = pos - line.from, e = s;
  const isW = (c: string) => /[\w$]/.test(c);
  while (s > 0 && isW(text[s - 1])) s--;
  while (e < text.length && isW(text[e])) e++;
  if (s === e) return null;
  const word = text.slice(s, e);
  const before = text.slice(0, s).match(/([\w$]+)\s*(?:\.|::)\s*$/);
  return { word, qualifier: before?.[1] };
}

async function goToDeclaration(view: EditorView, pos: number, path: string) {
  const w = wordAt(view, pos);
  const root = get().project?.root;
  if (!w || !root) return;
  const known = await definition(view, root, path, pos);
  if (known && known !== "outside") {
    const at = view.state.doc.lineAt(pos).number;
    const target = known.find((l) => !(l.path === path && l.line === at));
    if (target) return openFile(target.path, target.line, target.col);
    return findUsagesOf(w.word, path);
  }
  if (known === "outside") return notify("info", t("The declaration is outside the project"), w.word);
  const locs = await attempt(() => api.findDefinition(root, w.word, w.qualifier, path));
  if (!locs) return;
  const here = view.state.doc.lineAt(pos).number;
  const others = locs.filter((l) => !(l.path === path && l.line === here));
  if (!others.length) {
    // On the declaration itself, IDEA shows the usages instead.
    if (locs.length) return findUsagesOf(w.word, path);
    return notify("info", t("Cannot find declaration to go to"), w.word);
  }
  const l = others[0];
  openFile(l.path, l.line);
}

// ---------- The editor ----------

export function CodeEditor({ tabId, path }: { tabId: string; path: string }) {
  const root = useStore((s) => s.project?.root ?? "");
  const autoSave = useStore((s) => s.prefs.autoSave);
  const host = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  const menu = useMenu();
  const toggleBlame = async () => {
    const v = viewRef.current;
    if (!v) return;
    if (blameShown(v)) return hideBlame(v);
    // Git annotates the file on disk.
    await save();
    await loadBlame(v, root, path);
  };
  const gutterMenu = (e: MouseEvent) => {
    const v = viewRef.current;
    if (v) menu(e, [{ label: blameShown(v) ? t("Close Annotations") : t("Annotate with Git Blame"), icon: "history", run: toggleBlame }]);
  };
  const editorPrefs = useStore((s) => s.prefs);
  useEffect(() => {
    viewRef.current?.dispatch({ effects: viewConf.reconfigure(viewOptions(editorPrefs, gutterMenu)) });
  }, [editorPrefs.lineNumbers, editorPrefs.highlightLine, editorPrefs.wordWrap, editorPrefs.showWhitespace, editorPrefs.tabSize]);
  useEffect(() => {
    // Font changes don't resize the editor: remeasure line heights after the CSS variables apply.
    requestAnimationFrame(() => viewRef.current?.requestMeasure());
  }, [editorPrefs.editorFont, editorPrefs.editorFontSize, editorPrefs.editorLineHeight]);
  const savedText = useRef<string>("");
  const [content, setContent] = useState<FileContent | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [mode, setMode] = useState<"editor" | "split" | "preview">(() => (/\.(md|markdown|mdx)$/i.test(path) ? "split" : "editor"));
  const [previewText, setPreviewText] = useState("");
  const isMarkdown = /\.(md|markdown|mdx)$/i.test(path);
  const previewRef = useRef<HTMLDivElement>(null);
  const autoSaveRef = useRef(autoSave);
  autoSaveRef.current = autoSave;

  const save = async () => {
    const v = viewRef.current;
    if (!v) return;
    const text = v.state.doc.toString();
    if (text === savedText.current) return;
    try {
      await api.write(root, path, text);
      savedText.current = text;
      lspSaved(root, path);
      set((s) => ({ dirty: { ...s.dirty, [tabId]: false } }));
      refreshGit();
      updateMarks();
      if (blameShown(v)) loadBlame(v, root, path);
    } catch (e) {
      fail(e, "Can't save the file");
    }
  };

  const headText = useRef<string | null>(null);
  const updateMarks = () => {
    const v = viewRef.current;
    if (!v || headText.current === null) return;
    v.dispatch({ effects: setMarks.of(lineMarks(headText.current, v.state.doc.toString())) });
  };

  useEffect(() => {
    let alive = true;
    setContent(null);
    setError(null);
    api.read(root, path).then(
      (c) => alive && setContent(c),
      (e) => alive && setError(String(e.message ?? e)),
    );
    api.gitHead(root, path).then((h) => {
      headText.current = h ?? null;
      if (h === null && get().git?.changes.some((c) => c.path === path && c.code.includes("?"))) headText.current = "";
      updateMarks();
    }).catch(() => {});
    return () => {
      alive = false;
    };
  }, [root, path]);

  useEffect(() => {
    if (!content || content.text == null || !host.current) return;
    let saveTimer: number | undefined;
    const langConf = new Compartment();
    savedText.current = content.text;
    setPreviewText(content.text);
    loadBreakpoints(root);
    const view = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: content.text,
        extensions: [
          breakpointExtension(path),
          blameConf.of([]),
          viewConf.of(viewOptions(get().prefs, gutterMenu)),
          vcsGutter,
          foldGutter(),
          highlightSpecialChars(),
          history(),
          drawSelection(),
          dropCursor(),
          EditorState.allowMultipleSelections.of(true),
          indentOnInput(),
          intellijHighlight,
          bracketMatching(),
          closeBrackets(),
          completion(root, path),
          lspHover(root, path),
          rectangularSelection(),
          crosshairCursor(),
          highlightSelectionMatches(),
          langConf.of([]),
          keymap.of([
            { key: "Mod-s", run: () => { save(); return true; } },
            { key: "Mod-b", run: (v) => { goToDeclaration(v, v.state.selection.main.head, path); return true; } },
            { key: "Shift-F6", run: (v) => { renameSymbol(v, root, path); return true; } },
            { key: "Mod-Alt-l", run: (v) => { formatFile(v, root, path); return true; } },
            { key: "Alt-F7", run: (v) => { const w = wordAt(v, v.state.selection.main.head); if (w) findUsagesOf(w.word, path); return true; } },
            { key: "Mod-d", run: (v) => { const l = v.state.doc.lineAt(v.state.selection.main.head); v.dispatch({ changes: { from: l.to, insert: "\n" + l.text } }); return true; } },
            { key: "Mod-Backspace", run: (v) => { const l = v.state.doc.lineAt(v.state.selection.main.head); v.dispatch({ changes: { from: l.from, to: Math.min(l.to + 1, v.state.doc.length) } }); return true; } },
            ...closeBracketsKeymap, ...defaultKeymap, ...searchKeymap, ...historyKeymap, ...foldKeymap, ...completionKeymap, indentWithTab,
          ]),
          EditorView.domEventHandlers({
            mousedown: (e, v) => {
              if ((e.metaKey || e.ctrlKey) && e.button === 0) {
                const pos = v.posAtCoords({ x: e.clientX, y: e.clientY });
                if (pos != null) {
                  e.preventDefault();
                  goToDeclaration(v, pos, path);
                  return true;
                }
              }
              return false;
            },
            blur: () => {
              if (autoSaveRef.current) save();
              return false;
            },
          }),
          EditorView.updateListener.of((u) => {
            if (!u.docChanged) return;
            const dirty = u.state.doc.toString() !== savedText.current;
            if (get().dirty[tabId] !== dirty) set((s) => ({ dirty: { ...s.dirty, [tabId]: dirty } }));
            if (dirty) pinTab(tabId);
            window.clearTimeout(saveTimer);
            saveTimer = window.setTimeout(() => {
              updateMarks();
              setPreviewText(u.state.doc.toString());
              if (autoSaveRef.current) save();
            }, 800);
          }),
        ],
      }),
    });
    viewRef.current = view;
    editors.set(path, { root, view });
    const offCommand = onEditorCommand((c) => {
      if (get().activeTab !== tabId) return;
      if (c === "rename") renameSymbol(view, root, path);
      else if (c === "format") formatFile(view, root, path);
      else toggleBlame();
    });
    languageFor(path.split("/").pop() ?? path).then((l) => l && view.dispatch({ effects: langConf.reconfigure(l) }));
    updateMarks();
    const doReveal = () => {
      const r = reveal.get(path);
      if (!r) return;
      reveal.delete(path);
      const line = view.state.doc.line(Math.min(Math.max(1, r.line), view.state.doc.lines));
      const from = Math.min(line.from + (r.col ?? 0), line.to);
      view.dispatch({ selection: { anchor: from, head: Math.min(from + (r.length ?? 0), line.to) }, effects: EditorView.scrollIntoView(from, { y: "center" }) });
      view.focus();
    };
    doReveal();
    const offBreakpoints = bindBreakpoints(view, path);
    const offReveal = onReveal((p) => p === path && doReveal());
    const offFiles = onFiles(async (paths) => {
      if (!paths.includes(path)) return;
      const c = await api.read(root, path).catch(() => null);
      if (!c?.text || c.text === view.state.doc.toString()) return;
      if (view.state.doc.toString() === savedText.current) {
        savedText.current = c.text;
        view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: c.text } });
        set((s) => ({ dirty: { ...s.dirty, [tabId]: false } }));
      } else {
        notify("warning", t("File changed on disk"), path);
      }
    });
    return () => {
      window.clearTimeout(saveTimer);
      if (autoSaveRef.current && view.state.doc.toString() !== savedText.current) {
        api.write(root, path, view.state.doc.toString()).then(refreshGit).catch(() => {});
      }
      offReveal();
      offFiles();
      offBreakpoints();
      offCommand();
      if (editors.get(path)?.view === view) editors.delete(path);
      view.destroy();
      viewRef.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [content]);

  // Editor and preview scroll together (split mode): by source line, interpolated between the rendered blocks.
  useEffect(() => {
    const view = viewRef.current;
    const pane = previewRef.current;
    if (!isMarkdown || mode !== "split" || !view || !pane) return;
    const editor = view.scrollDOM;
    let anchors: Anchor[] | null = null;
    let expecting: "editor" | "preview" | null = null;
    const positions = () => (anchors ??= readAnchors(pane, view.state.doc.lines + 1));
    const move = (el: HTMLElement, to: number, who: "editor" | "preview") => {
      const before = el.scrollTop;
      el.scrollTop = to;
      if (el.scrollTop !== before) expecting = who;
    };
    const fromEditor = () => {
      if (expecting === "editor") { expecting = null; return; }
      const block = view.lineBlockAtHeight(editor.scrollTop);
      const line = view.state.doc.lineAt(block.from).number + (block.height ? (editor.scrollTop - block.top) / block.height : 0);
      move(pane, topForLine(positions(), line), "preview");
    };
    const fromPreview = () => {
      if (expecting === "preview") { expecting = null; return; }
      const line = lineForTop(positions(), pane.scrollTop);
      const n = Math.min(view.state.doc.lines, Math.max(1, Math.floor(line)));
      const block = view.lineBlockAt(view.state.doc.line(n).from);
      move(editor, block.top + (line - n) * block.height, "editor");
    };
    editor.addEventListener("scroll", fromEditor, { passive: true });
    pane.addEventListener("scroll", fromPreview, { passive: true });
    const resize = new ResizeObserver(() => { anchors = null; });
    resize.observe(pane);
    for (const c of pane.children) resize.observe(c);
    anchors = null;
    fromEditor();
    return () => {
      editor.removeEventListener("scroll", fromEditor);
      pane.removeEventListener("scroll", fromPreview);
      resize.disconnect();
    };
  }, [content, mode, isMarkdown, previewText]);

  // A preview tab leaves the focus in the Project tree; pinning it (double click) moves the focus here.
  const preview = useStore((s) => s.tabs.some((x) => x.id === tabId && x.kind === "file" && x.preview));
  useEffect(() => {
    if (!preview && get().activeTab === tabId) viewRef.current?.focus();
  }, [tabId, preview]);

  if (error) return <Empty title={t("Can't open the file")}>{error}</Empty>;
  if (!content) return <div className="editor-body" />;
  if (content.image) return <div className="image-view"><img src={content.image} alt={path} /></div>;
  if (content.tooLarge) return <Empty title={t("The file is too large to open")} />;
  if (content.binary) return <Empty title={t("Binary file")}>{t("HIDE doesn't show binary content.")}</Empty>;
  return (
    <div className="editor-body" style={{ flexDirection: "row" }}>
      {isMarkdown && (
        <div style={{ position: "absolute", right: 16, top: 6, zIndex: 3, display: "flex", gap: 2, background: "var(--bg-island)", borderRadius: 6 }}>
          <IconButton icon="editor-only" title={t("Editor Only")} pressed={mode === "editor"} onClick={() => setMode("editor")} />
          <IconButton icon="editor-preview" title={t("Editor and Preview")} pressed={mode === "split"} onClick={() => setMode("split")} />
          <IconButton icon="preview-only" title={t("Preview Only")} pressed={mode === "preview"} onClick={() => setMode("preview")} />
        </div>
      )}
      <div ref={host} className="cm-host" style={{ display: mode === "preview" ? "none" : "flex" }} />
      {isMarkdown && mode !== "editor" && (
        <div ref={previewRef} className="md-preview" style={{ borderLeft: mode === "split" ? "1px solid var(--border)" : 0 }} dangerouslySetInnerHTML={{ __html: renderMarkdown(previewText) }} />
      )}
    </div>
  );
}

export function useOpenInFind() {
  return () => showToolWindow("find");
}
