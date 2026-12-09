import { useEffect, useState } from "react";
import { api, type AgentHook, type HookActivity, type HookSet } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { attempt, onFiles, openFile } from "../../lib/actions";
import { on } from "../../lib/ipc";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton, Toggle, cx, useMenu } from "../../ui";
import { confirmDialog } from "../../lib/prompt";
import { useT } from "../../lib/i18n";

const TRIGGER: Record<string, string> = { FileSave: "On file save", FileCreate: "On file create", FileDelete: "On file delete", Stop: "When the agent stops", Manual: "Manual" };

/** Agent Hooks tool window: .hearth/hooks and .kiro/hooks, enable/trust/run, activity log. */
export default function HooksView() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [hooks, setHooks] = useState<HookSet | null>(null);
  const [activity, setActivity] = useState<HookActivity[]>([]);
  const [sel, setSel] = useState<string | null>(null);
  const menu = useMenu();
  const load = () => api.hooks(root).then(setHooks).catch(() => setHooks({ hooks: [], problems: [], hashes: {} }));
  useEffect(() => {
    load();
    api.hookActivity().then(setActivity).catch(() => {});
    const off1 = onFiles((p) => p.some((x) => x.includes("/hooks/") || x.startsWith(".hearth/hooks") || x.startsWith(".kiro/hooks")) && load());
    const off2 = on<{ type: string; activity?: HookActivity[] }>("host", (e) => e.type === "hookActivity" && e.activity && setActivity(e.activity));
    return () => { off1(); off2(); };
  }, [root]);
  const current = hooks?.hooks.find((h) => h.id === sel);
  const ctx = (e: React.MouseEvent, h: AgentHook) =>
    menu(e, [
      { label: t("Run Now"), icon: "run-play", disabled: !h.supported || !h.trusted, run: () => attempt(() => api.hookRun(root, h.id)) },
      { label: t("Edit"), icon: "edit", run: () => openFile(h.file) },
      { label: h.trusted ? t("Trusted") : t("Trust"), icon: "locked", disabled: h.trusted, run: () => attempt(() => api.hookTrust(root, h.file)).then(load) },
      { separator: true },
      { label: t("Delete…"), icon: "delete", run: async () => { if (await confirmDialog(t("Delete Hook"), h.name, { ok: t("Delete"), danger: true })) attempt(() => api.hookDelete(root, h.file, h.index)).then(load); } },
    ]);
  const actions = (
    <>
      <IconButton icon="add" title={t("New Hook…")} onClick={() => set({ dialog: { kind: "newHook" } })} />
      <IconButton icon="refresh" title={t("Refresh")} onClick={load} />
    </>
  );
  const mine = activity.filter((a) => a.root === root).slice(-30).reverse();
  return (
    <ToolWindow id="hooks" title={t("Agent Hooks")} actions={actions}>
      {hooks && !hooks.hooks.length ? (
        <Empty title={t("No hooks")}>
          <span className="subtle">{t("Hooks run an agent prompt or a command when files are saved, created or deleted, or when an agent stops.")}</span>
          <button className="btn primary" style={{ marginTop: 8 }} onClick={() => set({ dialog: { kind: "newHook" } })}>{t("New Hook…")}</button>
        </Empty>
      ) : (
        <div className="col fill">
          {hooks?.problems.map((p) => (
            <div key={p.file} className="banner warning"><Icon name="warning" /><span className="grow">{p.file}: {p.message}</span></div>
          ))}
          <div className="tree fill" role="listbox">
            {hooks?.hooks.map((h) => (
              <div key={h.id} role="option" aria-selected={sel === h.id} className={cx("agent-row", sel === h.id && "selected")} onClick={() => setSel(h.id)} onDoubleClick={() => openFile(h.file)} onContextMenu={(e) => ctx(e, h)}>
                <Icon name={h.action.type === "command" ? "terminal" : "ai"} size={18} />
                <div className="col grow">
                  <span className={cx("ellipsis", !h.enabled && "subtle")} style={{ fontWeight: 500 }}>{h.name}</span>
                  <span className="small subtle ellipsis">
                    {h.trigger ? t(TRIGGER[h.trigger]) : h.rawTrigger}{h.matcher ? ` · ${h.matcher}` : ""}
                    {!h.supported && ` · ${t("unsupported")}`}
                  </span>
                </div>
                {!h.trusted && h.action.type === "command" && <span className="chip warning" title={t("Commands run only after you trust the file")}>{t("Untrusted")}</span>}
                <Toggle on={h.enabled} onChange={(v) => attempt(() => api.hookSetEnabled(root, h.file, h.index, v)).then(load)} />
              </div>
            ))}
          </div>
          {current && (
            <div style={{ borderTop: "1px solid var(--border)", padding: "8px 12px", maxHeight: "35%", overflow: "auto" }} className="selectable">
              <div className="small subtle">{current.file}</div>
              {current.description && <div className="small">{current.description}</div>}
              <pre className="mono small" style={{ whiteSpace: "pre-wrap", margin: "6px 0 0" }}>
                {current.action.type === "agent" ? current.action.prompt : current.action.type === "command" ? `$ ${current.action.command}` : current.action.raw}
              </pre>
            </div>
          )}
          {mine.length > 0 && (
            <div style={{ borderTop: "1px solid var(--border)", maxHeight: 140, overflow: "auto", padding: "4px 0" }}>
              <div className="menu-header">{t("Activity")}</div>
              {mine.map((a) => (
                <div key={a.id + a.at} className="row small" style={{ padding: "0 12px", minHeight: 20 }}>
                  <span className="subtle">{new Date(a.at).toLocaleTimeString()}</span>
                  <span className="ellipsis">{a.hook}</span>
                  <span className="subtle ellipsis grow">{a.detail}</span>
                  <span className={a.outcome === "ok" || a.outcome === "started" ? "c-accent" : "c-warning"}>{a.outcome}</span>
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </ToolWindow>
  );
}
