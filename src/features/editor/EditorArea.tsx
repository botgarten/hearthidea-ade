import { useStore, set, type EditorTab } from "../../lib/store";
import { closeAllTabs, closeTab, pinTab, showEditor } from "../../lib/actions";
import { Tabs, IconButton, agentIcon, fileIcon, useMenu, type IconName } from "../../ui";
import { CodeEditor } from "./CodeEditor";
import { AgentTab } from "../agents/AgentTab";
import { DiffView } from "../vcs/DiffView";
import { MergeView } from "../vcs/MergeView";
import { SpecEditor } from "../specs/SpecEditor";
import { ReviewTab } from "../vcs/ReviewTab";
import { dotClass } from "../agents/status";
import { useT } from "../../lib/i18n";

function tabIcon(tab: EditorTab, kind?: string): IconName {
  switch (tab.kind) {
    case "file": return fileIcon(tab.title);
    case "agent": return agentIcon(kind ?? "shell");
    case "diff": return "diff";
    case "merge": return "merge";
    case "spec": return "documentation";
    case "cr": return "pr-open";
  }
}

function EmptyEditor() {
  const t = useT();
  return (
    <div className="editor-empty">
      <table>
        <tbody>
          <tr><td>{t("Search Everywhere")}</td><td>{t("Double ⇧")}</td></tr>
          <tr><td>{t("Go to File")}</td><td>⇧⌘O</td></tr>
          <tr><td>{t("New Agent Session")}</td><td>⌃⇧A</td></tr>
          <tr><td>{t("Recent Files")}</td><td>⌘E</td></tr>
          <tr><td>{t("Find in Files…")}</td><td>⇧⌘F</td></tr>
          <tr><td>{t("Commit")}</td><td>⌘K</td></tr>
        </tbody>
      </table>
    </div>
  );
}

export function EditorArea() {
  const t = useT();
  const tabs = useStore((s) => s.tabs);
  const activeTab = useStore((s) => s.activeTab);
  const dirty = useStore((s) => s.dirty);
  const runs = useStore((s) => s.runs);
  const changes = useStore((s) => s.git?.changes);
  const companion = useStore((s) => s.prefs.view === "agents");
  const menu = useMenu();
  const items = tabs.map((tab) => {
    const run = tab.kind === "agent" ? runs.find((r) => r.id === tab.runId) : undefined;
    const change = tab.kind === "file" ? changes?.find((c) => c.path === tab.path) : undefined;
    const vcs = change ? (change.code.includes("?") ? "vcs-untracked" : change.code.includes("A") ? "vcs-added" : "vcs-modified") : undefined;
    return {
      id: tab.id,
      label: <span className={vcs}>{tab.title}</span>,
      icon: tabIcon(tab, run?.kind),
      closable: true,
      modified: dirty[tab.id],
      className: tab.kind === "file" && tab.preview ? "preview" : undefined,
      title: tab.kind === "file" ? tab.path : tab.title,
      badge: run ? <span className={`dot ${dotClass(run)}`} /> : undefined,
    };
  });
  const tabMenu = (e: React.MouseEvent) => {
    const others = tabs.filter((x) => x.id !== activeTab);
    menu(e, [
      { label: t("Close All Tabs"), run: closeAllTabs },
      { label: t("Close Other Tabs"), disabled: !others.length, run: () => set((s) => ({ tabs: s.tabs.filter((x) => x.id === s.activeTab) })) },
      { label: t("Close Saved Tabs"), run: () => set((s) => ({ tabs: s.tabs.filter((x) => s.dirty[x.id]) })) },
    ]);
  };
  return (
    <div className="editor-area">
      {(tabs.length > 0 || companion) && (
        <div className="editor-tabs">
          <Tabs items={items} value={activeTab} onChange={(id) => set({ activeTab: id })} onClose={closeTab} onDoubleClick={pinTab} />
          {tabs.length > 0 && <IconButton icon="more" title={t("Tab Actions")} onClick={tabMenu} />}
          {companion && <IconButton icon="hide" title={t("Hide Editor (Tabs Stay Open)")} onClick={() => showEditor(false)} />}
        </div>
      )}
      {tabs.length === 0 && <EmptyEditor />}
      {tabs.map((tab) => {
        const visible = tab.id === activeTab;
        return (
          <div key={tab.id} className="editor-body" style={{ display: visible ? "flex" : "none" }}>
            {tab.kind === "file" && <CodeEditor tabId={tab.id} path={tab.path} />}
            {tab.kind === "agent" && <AgentTab runId={tab.runId} active={visible} />}
            {tab.kind === "diff" && <DiffView path={tab.path} staged={tab.staged} untracked={tab.untracked} text={tab.text} />}
            {tab.kind === "merge" && <MergeView tabId={tab.id} path={tab.path} />}
            {tab.kind === "spec" && <SpecEditor specId={tab.specId} />}
            {tab.kind === "cr" && <ReviewTab number={tab.number} />}
          </div>
        );
      })}
    </div>
  );
}
