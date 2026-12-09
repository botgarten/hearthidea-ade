import { useEffect, useRef, useState } from "react";
import { api, type MermaidDiagram } from "../../lib/ipc";
import { useStore } from "../../lib/store";
import { onFiles, openFile, sendToAgent } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton } from "../../ui";
import { useT } from "../../lib/i18n";
import { resolveTheme } from "../../lib/themes";

let seq = 0;

function Diagram({ source, dark }: { source: string; dark: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    (async () => {
      const mermaid = (await import("mermaid")).default;
      mermaid.initialize({ startOnLoad: false, theme: dark ? "dark" : "default", securityLevel: "strict", fontFamily: "Inter Variable, Inter, sans-serif" });
      try {
        const { svg } = await mermaid.render(`mmd-${++seq}`, source);
        if (alive && ref.current) { ref.current.innerHTML = svg; setError(null); }
      } catch (e) {
        if (alive) setError(String((e as Error).message ?? e));
      }
    })();
    return () => { alive = false; };
  }, [source, dark]);
  return error ? <div className="banner error"><Icon name="error" /><span className="grow mono small">{error}</span></div> : <div ref={ref} className="mermaid-view" />;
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
        <div className="col fill" style={{ overflow: "auto" }}>
          <div className="small subtle" style={{ padding: "4px 12px" }}>{current.file}:{current.line} · {current.kind}</div>
          <Diagram source={current.source} dark={dark} />
        </div>
      ) : null}
    </ToolWindow>
  );
}
