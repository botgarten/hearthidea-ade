import { useEffect } from "react";
import { api } from "../../lib/ipc";
import { get, set, useStore } from "../../lib/store";
import { attempt, onTerminalExit } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, IconButton } from "../../ui";
import { Xterm } from "../agents/Xterm";
import { useT } from "../../lib/i18n";

let counter = 0;
let opening: Promise<void> | null = null;

/** Opens the first terminal once, even if called twice at the same time (StrictMode, fast toggles). */
function ensureTerminal() {
  if (get().terminals.length || opening) return;
  opening = newTerminal().finally(() => { opening = null; });
}

export async function newTerminal(host?: boolean) {
  const { project, prefs } = get();
  if (!project) return;
  const onHost = host ?? prefs.terminalOnHost;
  const id = await attempt(() => api.terminalOpen(project.root, onHost), "Can't open a terminal");
  if (!id) return;
  counter++;
  set((s) => ({ terminals: [...s.terminals, { id, title: onHost ? `Local (${counter})` : `Sandbox (${counter})`, host: onHost }], activeTerminal: id }));
}

export function closeTerminal(id: string) {
  api.terminalClose(id).catch(() => {});
  set((s) => {
    const terminals = s.terminals.filter((x) => x.id !== id);
    return { terminals, activeTerminal: s.activeTerminal === id ? terminals[terminals.length - 1]?.id ?? null : s.activeTerminal };
  });
}

/** Terminal tool window (⌥F12): tabs of shells, sandboxed by default. */
export default function TerminalView() {
  const t = useT();
  const terminals = useStore((s) => s.terminals);
  const active = useStore((s) => s.activeTerminal);
  const open = useStore((s) => s.layout.open.bottom === "terminal" || s.layout.open.left === "terminal" || s.layout.open.right === "terminal");
  useEffect(() => {
    ensureTerminal();
    return onTerminalExit((id) => get().terminals.some((x) => x.id === id) && closeTerminal(id));
  }, []);
  const actions = (
    <>
      <IconButton icon="add" title={t("New Tab")} shortcut="⌘T" onClick={() => newTerminal()} />
      <IconButton icon="unlocked" title={t("New Local Tab (without sandbox)")} onClick={() => newTerminal(true)} />
    </>
  );
  return (
    <ToolWindow
      id="terminal"
      title={t("Terminal")}
      actions={actions}
      tabs={{
        items: terminals.map((x) => ({ id: x.id, label: x.title, icon: x.host ? ("unlocked" as const) : ("locked" as const), closable: true })),
        value: active,
        onChange: (id) => set({ activeTerminal: id }),
        onClose: closeTerminal,
      }}
    >
      {!terminals.length && <Empty title={t("No terminal")}><button className="btn primary" onClick={() => newTerminal()}>{t("New Tab")}</button></Empty>}
      {terminals.map((x) => (
        <div key={x.id} className="col fill" style={{ display: x.id === active ? "flex" : "none" }}>
          <Xterm id={x.id} active={open && x.id === active} />
        </div>
      ))}
    </ToolWindow>
  );
}
