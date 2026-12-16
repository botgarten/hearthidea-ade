import { useEffect, useRef, useState } from "react";
import { api, type MermaidDiagram } from "../../lib/ipc";
import { useStore } from "../../lib/store";
import { onFiles, openFile, sendToAgent } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton } from "../../ui";
import { useT } from "../../lib/i18n";
import { resolveTheme } from "../../lib/themes";
import { Canvas } from "./Canvas";
import { FlowDiagram } from "./FlowDiagram";
import { toModel, type ArchModel, type FlowDbLike } from "./model";

let seq = 0;

/** A theme colour as Mermaid can read it (`rgb(…)`), or undefined where the engine reports something else. */
function cssColor(name: string): string | undefined {
  const probe = document.createElement("span");
  probe.style.color = `var(${name})`;
  probe.style.display = "none";
  document.body.appendChild(probe);
  const c = getComputedStyle(probe).color;
  probe.remove();
  return /^(rgb|#)/.test(c) ? c : undefined;
}

async function mermaidLib(dark: boolean) {
  const mermaid = (await import("mermaid")).default;
  const bg = cssColor("--bg-island"), fg = cssColor("--fg-strong"), fg2 = cssColor("--fg-secondary");
  const line = cssColor("--fg-muted"), border = cssColor("--border-strong"), elev = cssColor("--bg-elev"), accent = cssColor("--accent");
  const themeVariables = Object.fromEntries(Object.entries({
    darkMode: dark, background: bg, fontFamily: "Inter Variable, Inter, sans-serif", fontSize: "13px",
    primaryColor: elev, primaryTextColor: fg, primaryBorderColor: border, secondaryColor: elev, tertiaryColor: bg,
    lineColor: line, textColor: fg, mainBkg: elev, nodeBorder: border, clusterBkg: bg, clusterBorder: border, titleColor: fg,
    edgeLabelBackground: bg, actorBkg: elev, actorBorder: border, actorTextColor: fg, actorLineColor: line,
    signalColor: fg2, signalTextColor: fg, labelBoxBkgColor: elev, labelBoxBorderColor: border, labelTextColor: fg,
    loopTextColor: fg, noteBkgColor: elev, noteBorderColor: accent, noteTextColor: fg, activationBkgColor: elev,
    activationBorderColor: accent, sequenceNumberColor: bg,
  }).filter(([, v]) => v !== undefined));
  mermaid.initialize({
    startOnLoad: false, securityLevel: "strict", theme: "base", themeVariables,
    fontFamily: "Inter Variable, Inter, sans-serif",
    flowchart: { curve: "basis", padding: 14 },
    sequence: { actorMargin: 56, boxMargin: 10, messageMargin: 38, mirrorActors: false, noteMargin: 12 },
    themeCSS: ".actor, .node rect, .node polygon, .node path { rx: 6px; ry: 6px; } .messageText { font-size: 12px; } .loopText, .labelText { font-size: 11px; }",
  });
  return mermaid;
}

/** Any Mermaid diagram, drawn by Mermaid in the app's colours. */
function MermaidSvg({ source, dark }: { source: string; dark: boolean }) {
  const stage = useRef<HTMLDivElement>(null);
  const [svg, setSvg] = useState<{ html: string; w: number; h: number } | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    (async () => {
      try {
        const mermaid = await mermaidLib(dark);
        const { svg } = await mermaid.render(`mmd-${++seq}`, source);
        if (!alive) return;
        // Mermaid sizes the SVG to its container; draw it at its natural size and let the canvas scale it.
        const m = /viewBox="[\d.-]+ [\d.-]+ ([\d.]+) ([\d.]+)"/.exec(svg);
        setSvg({ html: svg, w: m ? +m[1] : 800, h: m ? +m[2] : 600 });
        setError(null);
      } catch (e) {
        if (alive) setError(String((e as Error).message ?? e));
      }
    })();
    return () => { alive = false; };
  }, [source, dark]);
  useEffect(() => {
    const el = stage.current?.querySelector("svg");
    if (!el || !svg) return;
    el.style.maxWidth = "none";
    el.setAttribute("width", String(svg.w));
    el.setAttribute("height", String(svg.h));
  }, [svg]);

  if (error) return <div className="banner error"><Icon name="error" /><span className="grow mono small">{error}</span></div>;
  return (
    <Canvas size={svg && { w: svg.w, h: svg.h }}>
      {() => <div ref={stage} dangerouslySetInnerHTML={{ __html: svg?.html ?? "" }} />}
    </Canvas>
  );
}

/** Flowcharts become architecture models; anything Mermaid cannot read as one stays a Mermaid drawing. */
function useModel(source: string, dark: boolean): ArchModel | null | undefined {
  const [model, setModel] = useState<ArchModel | null | undefined>(undefined);
  useEffect(() => {
    let alive = true;
    (async () => {
      try {
        const mermaid = await mermaidLib(dark);
        const d = await mermaid.mermaidAPI.getDiagramFromText(source);
        const m = d.type.startsWith("flowchart") ? toModel(d.db as unknown as FlowDbLike) : null;
        if (alive) setModel(m && m.nodes.length ? m : null);
      } catch {
        if (alive) setModel(null);
      }
    })();
    return () => { alive = false; };
  }, [source, dark]);
  return model;
}

function Diagram({ diagram, dark, root, classic }: { diagram: MermaidDiagram; dark: boolean; root: string; classic: boolean }) {
  const model = useModel(diagram.source, dark);
  if (model === undefined) return null;
  if (model && !classic) return <FlowDiagram diagram={diagram} model={model} root={root} />;
  return (
    <div className="col fill" style={{ overflow: "hidden", minHeight: 0 }}>
      <div className="arch-toolbar"><span className="small subtle grow ellipsis">{diagram.file}:{diagram.line} · {diagram.kind}</span></div>
      <MermaidSvg source={diagram.source} dark={dark} />
    </div>
  );
}

const UPDATE_PROMPT =
  "Update the Mermaid architecture diagrams in docs/architecture.md so they match the current code (components, dependencies, data flow). Create the file if it doesn't exist. " +
  "For flowcharts: group elements into boundaries with subgraphs, label each element as \"Name<br/>type · technology\", and mark its kind with a class where the shape does not already say it (:::person, :::app, :::service, :::database, :::queue, :::external); use [(…)] for databases.";

/** Architecture tool window: Mermaid diagrams found in the project's Markdown, rendered live. */
export default function ArchitectureView() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const theme = useStore((s) => s.prefs.theme);
  const dark = resolveTheme(theme).dark;
  const [diagrams, setDiagrams] = useState<MermaidDiagram[] | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const [classic, setClassic] = useState(() => localStorage.getItem("hearth.arch.classic") === "1");
  const load = () => api.mermaid(root).then(setDiagrams).catch(() => setDiagrams([]));
  useEffect(() => {
    load();
    return onFiles((p) => p.some((x) => /\.(md|mmd|mermaid)$/i.test(x)) && load());
  }, [root]);
  const toggleClassic = () => setClassic((c) => { localStorage.setItem("hearth.arch.classic", c ? "0" : "1"); return !c; });
  const current = diagrams?.find((d) => d.id === sel) ?? diagrams?.[0];
  return (
    <ToolWindow
      id="architecture"
      title={t("Architecture")}
      tabs={diagrams?.length ? { items: diagrams.map((d) => ({ id: d.id, label: d.title })), value: current?.id ?? null, onChange: setSel } : undefined}
      actions={
        <>
          <IconButton icon="edit" title={t("Edit Source")} disabled={!current} onClick={() => current && openFile(current.file, current.line)} />
          <IconButton icon="preview-only" pressed={classic} title={t("Show as Plain Mermaid")} onClick={toggleClassic} />
          <IconButton icon="ai" title={t("Ask Agent to Update Architecture Diagrams")} onClick={() => sendToAgent(UPDATE_PROMPT)} />
          <IconButton icon="refresh" title={t("Refresh")} onClick={load} />
        </>
      }
    >
      {diagrams && !diagrams.length ? (
        <Empty title={t("No diagrams")}>
          <span className="subtle">{t("Mermaid blocks in Markdown files appear here.")}</span>
          <button className="btn" style={{ marginTop: 8 }} onClick={() => sendToAgent("Document the architecture of this project in docs/architecture.md with Mermaid diagrams (components, dependencies, main data flows). " + UPDATE_PROMPT.split(". ").slice(1).join(". "))}>{t("Let the Agent Draw One")}</button>
        </Empty>
      ) : current ? (
        <Diagram key={current.id} diagram={current} dark={dark} root={root} classic={classic} />
      ) : null}
    </ToolWindow>
  );
}
