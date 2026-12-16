// Settings › Tools › Agents › GitHub Copilot CLI: the CLI's own settings, read and changed with
// `copilot config` inside the sandbox, plus HearthIDEA's experimental native chat.
import { useEffect, useMemo, useState } from "react";
import { api, type CopilotScope, type CopilotSettingHelp } from "../../lib/ipc";
import { set, setPrefs, useStore } from "../../lib/store";
import { attempt, openFile } from "../../lib/actions";
import { Button, Icon, IconButton, Toggle, cx } from "../../ui";
import { useT } from "../../lib/i18n";
import { ListEditor, Row, Section } from "./SettingsDialog";

type Values = Record<string, unknown>;

/** `{"footer": {"showQuota": false}}` → `{"footer.showQuota": false}` (lists stay lists). */
export function flattenSettings(v: Values, prefix = ""): Values {
  const out: Values = {};
  for (const [k, x] of Object.entries(v)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (x && typeof x === "object" && !Array.isArray(x)) Object.assign(out, flattenSettings(x as Values, key));
    else out[key] = x;
  }
  return out;
}

const EFFORTS = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];
const SCOPES: { id: CopilotScope; label: string; hint: string }[] = [
  { id: "user", label: "User", hint: "~/.copilot/settings.json — all your projects." },
  { id: "repo", label: "Repository", hint: ".github/copilot/settings.json — shared with everyone using this repository." },
  { id: "local", label: "Local", hint: ".github/copilot/settings.local.json — this repository, only for you." },
];

let helpCache: CopilotSettingHelp[] | null = null;

/** Booleans the CLI documents with a default ("defaults to `true`"). */
function defaultOf(help: CopilotSettingHelp | undefined): boolean | undefined {
  const m = help && /defaults? to `?(true|false)`?/i.exec(help.description);
  return m ? m[1] === "true" : undefined;
}

export function CopilotPage() {
  const t = useT();
  const root = useStore((s) => s.project?.root);
  const prefs = useStore((s) => s.prefs);
  const [scope, setScope] = useState<CopilotScope>("user");
  const [values, setValues] = useState<Values | null>(null);
  const [help, setHelp] = useState<CopilotSettingHelp[] | null>(helpCache);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const flat = useMemo(() => flattenSettings(values ?? {}), [values]);
  const helpOf = (k: string) => help?.find((h) => h.key === k);

  const reload = async () => {
    if (!root) return;
    try {
      setValues(await api.copilotConfigList(root, scope));
      setError(null);
    } catch (e) {
      setValues({});
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  useEffect(() => { setValues(null); reload(); }, [root, scope]);
  useEffect(() => {
    if (!root || helpCache) return;
    api.copilotConfigHelp(root).then((h) => { helpCache = h; setHelp(h); }).catch(() => {});
  }, [root]);

  const change = async (op: () => Promise<void>) => {
    setBusy(true);
    const ok = await attempt(op, t("Can't change the Copilot setting"));
    setBusy(false);
    if (ok !== undefined) reload();
  };
  const put = (key: string, value: string) => change(() => api.copilotConfigSet(root!, scope, key, value));
  const drop = (key: string, item?: string) => change(() => api.copilotConfigRemove(root!, scope, key, item));

  if (!root) {
    return (
      <Section title="GitHub Copilot CLI">
        <div className="banner"><Icon name="info" /><span className="grow">{t("Open a project: HearthIDEA reads the Copilot settings with the CLI in the sandbox of a project.")}</span></div>
      </Section>
    );
  }

  const isSet = (k: string) => k in flat;
  const reset = (k: string) => isSet(k) && <button className="link small" disabled={busy} onClick={() => drop(k)}>{t("Reset")}</button>;
  const bool = (k: string, label: string, hint?: string) => {
    const h = helpOf(k);
    const v = flat[k];
    const on = typeof v === "boolean" ? v : defaultOf(h) ?? false;
    return (
      <Row label={label} hint={hint ?? h?.description}>
        <span className="row">{reset(k)}<Toggle on={on} onChange={(x) => put(k, String(x))} /></span>
      </Row>
    );
  };
  const select = (k: string, label: string, choices: string[], hint?: string) => {
    const v = typeof flat[k] === "string" ? (flat[k] as string) : "";
    return (
      <Row label={label} hint={hint ?? helpOf(k)?.description}>
        <span className="row">
          {reset(k)}
          <select className="select" value={v} disabled={busy} onChange={(e) => (e.target.value ? put(k, e.target.value) : drop(k))}>
            <option value="">{t("Default")}</option>
            {v && !choices.includes(v) && <option value={v}>{v}</option>}
            {choices.map((c) => <option key={c} value={c}>{c}</option>)}
          </select>
        </span>
      </Row>
    );
  };
  const list = (k: string, title: string, placeholder: string) => {
    const items = Array.isArray(flat[k]) ? (flat[k] as unknown[]).map(String) : [];
    return (
      <Section title={title} hint={helpOf(k)?.description}>
        <ListEditor items={items} placeholder={placeholder} empty={t("None")}
          render={(x) => <span className="mono grow ellipsis">{x}</span>}
          onAdd={(x) => put(k, x)} onRemove={(i) => drop(k, items[i])} />
      </Section>
    );
  };
  const models = helpOf("model")?.values ?? [];
  const user = scope === "user";
  const file = scope === "repo" ? `${root}/.github/copilot/settings.json` : scope === "local" ? `${root}/.github/copilot/settings.local.json` : null;

  return (
    <>
      <div className="set-intro">
        <Icon name="agent-copilot" size={28} />
        <div className="col grow">
          <strong>GitHub Copilot CLI</strong>
          <span className="small subtle">{t("These are the CLI's own settings. HearthIDEA changes them with “copilot config” in the sandbox; the CLI checks every value. They apply to new sessions.")}</span>
        </div>
        <Button small icon="add" onClick={() => set({ settingsOpen: null, dialog: { kind: "startAgent", data: { kind: "copilot" } } })}>{t("New Copilot Session…")}</Button>
      </div>

      <Section title={t("HearthIDEA")}>
        <Row label={t("Native chat window (experimental)")} hint={t("New Copilot sessions open as chat instead of a terminal. Switch any session with the button in its toolbar.")}>
          <Toggle on={prefs.copilotChat} onChange={(v) => setPrefs({ copilotChat: v })} />
        </Row>
        <Row label={t("Sign-in")} hint={t("Runs “copilot login” in the sandbox.")}>
          <Button small onClick={() => set({ settingsOpen: null, dialog: { kind: "startAgent", data: { kind: "copilot", login: true } } })}>{t("Log In…")}</Button>
        </Row>
      </Section>

      <div className="row copilot-scope">
        <div className="seg" role="tablist" aria-label={t("Settings file")}>
          {SCOPES.map((s) => (
            <button key={s.id} role="tab" aria-selected={scope === s.id} className={cx(scope === s.id && "on")} onClick={() => setScope(s.id)}>{t(s.label)}</button>
          ))}
        </div>
        <span className="small subtle ellipsis grow" title={t(SCOPES.find((s) => s.id === scope)!.hint)}>{t(SCOPES.find((s) => s.id === scope)!.hint)}</span>
        {file && Object.keys(flat).length > 0 && <button className="link small" onClick={() => { set({ settingsOpen: null }); openFile(file); }}>{t("Open File")}</button>}
        <IconButton icon="refresh" size="small" title={t("Refresh")} onClick={reload} />
      </div>
      {error && <div className="banner error"><Icon name="error" /><span className="grow selectable">{error}</span></div>}
      {!values ? <div className="le-empty">{t("Loading…")}</div> : (
        <>
          <Section title={t("Model")}>
            {select("model", t("Model"), models)}
            {select("effortLevel", t("Reasoning effort"), EFFORTS)}
            {select("contextTier", t("Context window"), ["default", "long_context"])}
            {select("planModel", t("Model for plan mode"), models)}
          </Section>
          <Section title={t("Permissions")}>
            {user && select("defaultPermissionMode", t("Approvals"), ["manual", "assisted", "allow-all"],
              t("manual: Copilot asks before writing files and running commands. assisted: an AI judge approves what looks safe (not a security boundary). allow-all: never asks."))}
            {user && select("defaultMode", t("Start in mode"), ["interactive", "plan", "autopilot"])}
            {user && bool("askUser", t("Clarifying questions"), t("Copilot may ask structured questions; HearthIDEA shows them as a form in the chat."))}
          </Section>
          {user && list("allowedUrls", t("Allowed URLs"), "github.com, *.example.com, https://docs.example.com")}
          {list("deniedUrls", t("Denied URLs"), "example.com")}
          {user && (
            <Section title={t("Behaviour")}>
              {bool("memory", t("Memory across sessions"))}
              {bool("includeCoAuthoredBy", t("Co-authored-by trailer in commits"))}
              {bool("continueOnAutoMode", t("Switch to Auto when rate-limited"))}
              {bool("experimental", t("Copilot experimental features"))}
            </Section>
          )}
          {list("disabledMcpServers", t("Disabled MCP servers"), "server-name")}
          {list("disabledSkills", t("Disabled skills"), "skill-name")}
          <AllSettings flat={flat} help={help ?? []} busy={busy} put={put} drop={drop} />
        </>
      )}
    </>
  );
}

/** Every value of this scope, plus a field for any setting the CLI knows. */
function AllSettings({ flat, help, busy, put, drop }: {
  flat: Values; help: CopilotSettingHelp[]; busy: boolean; put: (k: string, v: string) => void; drop: (k: string, item?: string) => void;
}) {
  const t = useT();
  const [key, setKey] = useState("");
  const [value, setValue] = useState("");
  const h = help.find((x) => x.key === key);
  const entries = Object.entries(flat).sort(([a], [b]) => a.localeCompare(b));
  // One row per value; a list gets one row per item.
  const rows: [string, unknown, boolean][] = entries.flatMap(([k, v]): [string, unknown, boolean][] =>
    Array.isArray(v) ? v.map((x) => [k, x, true]) : [[k, v, false]]);
  return (
    <Section title={t("All settings")} hint={t("Values set in this file. Lists show one item per row. Use any setting from “copilot help config”.")}>
      <div className="list-editor">
        <div className="le-body">
          {!entries.length && <div className="le-empty">{t("Nothing set here: Copilot uses its defaults.")}</div>}
          {rows.map(([k, v, item], i) => (
            <div key={`${k}:${i}`} className="le-row" title={help.find((x) => x.key === k)?.description}>
              <span className="mono small grow ellipsis">{k}</span>
              <span className="mono small subtle ellipsis copilot-value">{typeof v === "string" ? v : JSON.stringify(v)}</span>
              <IconButton icon="close" size="small" title={t("Remove")} className="le-remove" disabled={busy} onClick={() => drop(k, item ? String(v) : undefined)} />
            </div>
          ))}
        </div>
        <div className="le-add">
          <input className="field mono" list="copilot-keys" placeholder={t("setting, e.g. footer.showQuota")} value={key} spellCheck={false} onChange={(e) => setKey(e.target.value)} />
          <datalist id="copilot-keys">{help.map((x) => <option key={x.key} value={x.key} />)}</datalist>
          {h?.values.length ? (
            <select className="select grow" value={value} onChange={(e) => setValue(e.target.value)}>
              <option value="">—</option>
              {h.values.map((v) => <option key={v} value={v}>{v}</option>)}
            </select>
          ) : (
            <input className="field grow mono" placeholder={t("value")} value={value} spellCheck={false} onChange={(e) => setValue(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && key && value && (put(key.trim(), value), setValue(""))} />
          )}
          <Button small disabled={!key.trim() || !value || busy} onClick={() => { put(key.trim(), value); setValue(""); }}>{t("Set")}</Button>
        </div>
        {h && <div className="set-hint copilot-help">{h.description}</div>}
      </div>
    </Section>
  );
}
