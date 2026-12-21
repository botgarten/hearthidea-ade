import { useEffect } from "react";
import { PopupHost } from "./ui";
import { Workbench } from "./workbench/Workbench";
import { get, set, setPrefs, useStore, type Side, type ToolWindowId } from "./lib/store";
import { initEvents, openProject, openAgentTab, openFile, openTab, setSplit } from "./lib/actions";
import { api } from "./lib/ipc";
import { initDebugEvents } from "./features/debug/debugState";
import { applyTheme } from "./lib/themes";
import { showAfterUpdate } from "./features/whatsnew/whatsNew";
import { listenMenu, notifyUpdate } from "./lib/mainMenu";

function useTheme() {
  const theme = useStore((s) => s.prefs.theme);
  const compact = useStore((s) => s.prefs.compact);
  const lang = useStore((s) => s.prefs.lang);
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const th = applyTheme(theme);
      api.agentSetDark(th.dark).catch(() => {});
    };
    apply();
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [theme]);
  useEffect(() => {
    if (compact) document.documentElement.dataset.compact = "";
    else delete document.documentElement.dataset.compact;
  }, [compact]);
  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);
  const p = useStore((s) => s.prefs);
  useEffect(() => {
    const st = document.documentElement.style;
    st.setProperty("--fs-ui", `${p.uiFontSize}px`);
    st.setProperty("--font-editor", `"${p.editorFont}", var(--font-mono)`);
    st.setProperty("--fs-code", `${p.editorFontSize}px`);
    st.setProperty("--lh-code", `${Math.round(p.editorFontSize * p.editorLineHeight)}px`);
    st.setProperty("--code-ligatures", p.ligatures ? "normal" : "none");
    st.setProperty("scroll-behavior", p.smoothScroll ? "smooth" : "auto");
  }, [p.uiFontSize, p.editorFont, p.editorFontSize, p.editorLineHeight, p.ligatures, p.smoothScroll]);
}

let started = false;

export function App() {
  useTheme();
  useEffect(() => {
    const platform = navigator.platform.toLowerCase();
    document.documentElement.dataset.os = platform.includes("mac") ? "mac" : platform.includes("win") ? "windows" : "other";
    const offEvents = initEvents();
    const offDebug = initDebugEvents();
    const offMenu = listenMenu();
    const off = () => { offEvents(); offDebug(); offMenu(); };
    const { recent, prefs } = get();
    const q = new URLSearchParams(location.search);
    const first = !started;
    started = true;
    if (!first) {
      // StrictMode runs this effect twice in dev: only the first run opens projects.
    } else if (import.meta.env.DEV && q.has("mock")) {
      // Design fixtures: ?mock&project=…&open=left:project,bottom:run&settings=sandbox&dialog=startAgent&theme=dark&view=classic&debug=5005 &spec=.hearth/specs/vouchers
      if (q.get("theme")) set((s) => ({ prefs: { ...s.prefs, theme: q.get("theme") as "light" } }));
      if (q.get("view")) setPrefs({ view: q.get("view") === "classic" ? "classic" : "agents" });
      if (q.get("lang")) set((s) => ({ prefs: { ...s.prefs, lang: q.get("lang") as "en" } }));
      if (q.get("project")) openProject(q.get("project")!).then(() => {
        const open = { left: null, right: null, bottom: null } as Record<string, string | null>;
        for (const kv of (q.get("open") ?? "").split(",").filter(Boolean)) { const [side, id] = kv.split(":"); open[side] = id; }
        const size = { ...get().layout.size } as Record<string, number>;
        for (const kv of (q.get("size") ?? "").split(",").filter(Boolean)) { const [side, px] = kv.split(":"); size[side] = Number(px); }
        set((s) => ({ layout: { ...s.layout, open: open as typeof s.layout.open, size: size as typeof s.layout.size } }));
        for (const kv of (q.get("split") ?? "").split(",").filter(Boolean)) { const [side, id] = kv.split(":"); set((s) => ({ layout: { ...s.layout, sides: { ...s.layout.sides, [id]: side as Side } } })); setSplit(id as ToolWindowId, true); }
        if (q.get("file")) setTimeout(() => openFile(q.get("file")!), 200);
        if (q.get("spec")) setTimeout(() => openTab({ id: `spec:${q.get("spec")}`, kind: "spec", specId: q.get("spec")!, title: "Spec" }), 300);
        if (q.get("debug")) setTimeout(() => import("./features/debug/debugState").then((m) => {
          m.loadBreakpoints(get().project!.root);
          if (q.get("file")) m.toggleBreakpoint(q.get("file")!, 18);
          m.attachToPort(Number(q.get("debug")));
        }), 400);
        if (q.get("agent")) setTimeout(() => { const r = get().runs.find((x) => x.id === q.get("agent")); if (r) openAgentTab(r); }, 300);
      });
      if (q.get("settings")) set({ settingsOpen: q.get("settings") });
      if (q.get("dialog")) set({ dialog: { kind: q.get("dialog")! } });
      if (q.has("switcher")) setTimeout(() => import("./features/agents/SessionSwitcher").then((m) => m.openSwitcher(null)), 600);
      if (q.has("update")) showAfterUpdate();
    } else {
      showAfterUpdate().catch(() => {});
      if (recent[0] && prefs.reopenProject) openProject(recent[0]);
    }
    api.agentSetJournal(prefs.journal).catch(() => {});
    if (first && prefs.checkUpdates) {
      api.checkUpdate()
        .then((u) => u.available && notifyUpdate(u))
        .catch(() => {});
    }
    // No browser context menu except in text fields.
    const ctx = (e: MouseEvent) => {
      const el = e.target as HTMLElement;
      if (!el.closest("input, textarea, .cm-editor, .xterm, .selectable")) e.preventDefault();
    };
    window.addEventListener("contextmenu", ctx);
    return () => {
      off();
      window.removeEventListener("contextmenu", ctx);
    };
  }, []);
  return (
    <PopupHost>
      <Workbench />
    </PopupHost>
  );
}
