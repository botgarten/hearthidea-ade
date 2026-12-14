import { useState } from "react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { api, type SettingsImport } from "../../lib/ipc";
import { get, setPrefs } from "../../lib/store";
import { attempt, notify } from "../../lib/actions";
import { Button, Check, Dialog, Icon } from "../../ui";
import { useT } from "../../lib/i18n";
import { mergeImport, sharedPrefs } from "./share";

const FILTERS = [{ name: "JSON", extensions: ["json"] }];

/** Export / import buttons for the settings dialog. `onImported` lets the open page reload. */
export function ImportExport({ onImported }: { onImported: () => void }) {
  const t = useT();
  const [pending, setPending] = useState<SettingsImport | null>(null);

  const exportFile = async () => {
    const path = await saveDialog({ defaultPath: "hearthidea-settings.json", filters: FILTERS });
    if (!path) return;
    const ok = await attempt(() => api.exportSettings(path, sharedPrefs(get().prefs)).then(() => true), "Can't export the settings");
    if (ok) notify("success", t("Settings exported"), t("Without credentials and project-specific rules."));
  };
  const importFile = async () => {
    const path = await openDialog({ filters: FILTERS });
    if (typeof path !== "string") return;
    const preview = await attempt(() => api.previewSettingsImport(path), "Can't import the settings");
    if (preview) setPending(preview);
  };

  return (
    <>
      <Button small onClick={importFile}>{t("Import…")}</Button>
      <Button small onClick={exportFile}>{t("Export…")}</Button>
      {pending && <ImportDialog preview={pending} onClose={() => setPending(null)} onImported={onImported} />}
    </>
  );
}

/** Lists everything a file would add, so nothing widens the sandbox unseen. */
function ImportDialog({ preview, onClose, onImported }: { preview: SettingsImport; onClose: () => void; onImported: () => void }) {
  const t = useT();
  const prefs = sharedPrefs(preview.preferences);
  const current = sharedPrefs(get().prefs) as Record<string, unknown>;
  const changedPrefs = Object.entries(prefs).filter(([k, v]) => current[k] !== v);
  const entries = [
    ...preview.domains.map((d) => ({ key: `d:${d}`, icon: "web" as const, label: d, write: false })),
    ...preview.ports.map((p) => ({ key: `p:${p}`, icon: "ports" as const, label: `localhost:${p}`, write: false })),
    ...preview.folders.map((f) => ({ key: `f:${f.path}`, icon: "folder" as const, label: f.path, write: f.write })),
  ];
  const [off, setOff] = useState<Set<string>>(new Set());
  const [takePrefs, setTakePrefs] = useState(true);
  const [busy, setBusy] = useState(false);
  const chosen = entries.filter((e) => !off.has(e.key)).length;
  const nothing = !entries.length && !changedPrefs.length;

  const apply = async () => {
    setBusy(true);
    const ok = await attempt(async () => {
      if (chosen) {
        const add = {
          domains: preview.domains.filter((d) => !off.has(`d:${d}`)),
          ports: preview.ports.filter((p) => !off.has(`p:${p}`)),
          folders: preview.folders.filter((f) => !off.has(`f:${f.path}`)),
        };
        await api.saveSandboxSettings(mergeImport(await api.sandboxSettings(), add));
      }
      if (takePrefs && changedPrefs.length) setPrefs(prefs);
      return true;
    }, "Can't import the settings");
    setBusy(false);
    if (!ok) return;
    notify("success", t("Settings imported"), t("They apply to new sessions and runs."));
    onImported();
    onClose();
  };

  return (
    <Dialog title={t("Import Settings")} onClose={onClose} width={560}
      footer={<><span className="grow" /><Button onClick={onClose}>{t("Cancel")}</Button><Button variant="primary" disabled={busy || (!chosen && !(takePrefs && changedPrefs.length))} onClick={apply}>{t("Import")}</Button></>}>
      <div className="col" style={{ gap: 8 }}>
        {nothing && <span>{t("Nothing new in this file.")}</span>}
        {entries.length > 0 && (
          <>
            <div className="banner warning rounded"><Icon name="warning" /><span className="grow">{t("These entries widen what agents and builds may access. Import only what you trust.")}</span></div>
            {entries.map((e) => (
              <div key={e.key} className="row" style={{ gap: 8 }}>
                <Check on={!off.has(e.key)} onChange={(on) => setOff((s) => { const n = new Set(s); if (on) n.delete(e.key); else n.add(e.key); return n; })} />
                <Icon name={e.icon} size={14} />
                <span className="mono small grow selectable" style={{ wordBreak: "break-all" }}>{e.label}</span>
                {e.write && <span className="chip warning">{t("Write")}</span>}
              </div>
            ))}
          </>
        )}
        {changedPrefs.length > 0 && <Check on={takePrefs} onChange={setTakePrefs} label={`${t("Appearance and editor settings")} (${changedPrefs.length})`} />}
        {preview.rejected.length > 0 && (
          <>
            <span className="small subtle">{t("Skipped")}</span>
            {preview.rejected.map((r, i) => (
              <span key={i} className="small subtle" style={{ wordBreak: "break-all" }}><span className="mono">{r.entry}</span> · {t(r.reason)}</span>
            ))}
          </>
        )}
      </div>
    </Dialog>
  );
}
