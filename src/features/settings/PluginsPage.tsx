import { useEffect, useMemo, useState } from "react";
import { marked } from "marked";
import DOMPurify from "dompurify";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type AgentInfo, type AgentKind, type InstalledPlugin, type PluginCapabilities, type PluginCatalog, type PluginEntry, type PluginPreview } from "../../lib/ipc";
import { attempt, notify } from "../../lib/actions";
import { Button, Check, Empty, Icon, IconButton, SearchField, Tabs, agentIcon, cx } from "../../ui";
import { useT } from "../../lib/i18n";

const md = (s: string) => DOMPurify.sanitize(marked.parse(s, { async: false }) as string);
const PLUGIN_AGENTS: AgentKind[] = ["claude", "codex", "copilot", "gemini", "opencode"];
const ago = (ms?: number | null) => (ms ? new Date(ms).toLocaleString() : "—");

/** What a plugin brings, grouped; the parts that run programs are called out. */
function CapabilityList({ caps }: { caps: PluginCapabilities }) {
  const t = useT();
  const prompts: [string, string[]][] = [
    [t("Slash commands"), caps.commands.map((c) => `/${c}`)],
    [t("Subagents"), caps.agents],
    [t("Skills"), caps.skills],
    [t("Output styles"), caps.outputStyles],
  ];
  const nothing = !caps.executes && prompts.every(([, v]) => !v.length);
  return (
    <div className="plg-caps">
      {nothing && <div className="subtle">{t("No components found.")}</div>}
      {prompts.filter(([, v]) => v.length).map(([label, v]) => (
        <div key={label} className="plg-cap">
          <span className="plg-cap-label">{label}</span>
          <span className="plg-cap-items">{v.map((x) => <code key={x}>{x}</code>)}</span>
        </div>
      ))}
      {caps.executes && (
        <div className="plg-exec">
          <div className="plg-exec-title"><Icon name="warning" />{t("Runs programs inside the agent's sandbox")}</div>
          {caps.hooks.map((h, i) => (
            <div key={`h${i}`} className="plg-exec-row">
              <span className="chip">{t("Hook")} · {h.event}{h.matcher ? ` (${h.matcher})` : ""}</span>
              <code>{h.command}</code>
            </div>
          ))}
          {caps.mcpServers.map((s) => (
            <div key={`m${s.name}`} className="plg-exec-row">
              <span className="chip">MCP · {s.name} · {s.transport}</span>
              <code>{s.target}</code>
            </div>
          ))}
          {caps.lspServers.map((s) => (
            <div key={`l${s.name}`} className="plg-exec-row">
              <span className="chip">LSP · {s.name}</span>
              <code>{s.target}</code>
            </div>
          ))}
          {caps.domains.length > 0 && (
            <div className="plg-exec-row">
              <span className="chip">{t("Network")}</span>
              <span>{t("The sandbox will allow")} {caps.domains.map((d) => <code key={d}>{d}</code>)}</span>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

function AgentChecks({ value, onChange, supported, agents }: { value: AgentKind[]; onChange: (v: AgentKind[]) => void; supported: AgentKind[]; agents: AgentInfo[] }) {
  const t = useT();
  return (
    <div className="plg-agents">
      {PLUGIN_AGENTS.map((k) => {
        const ok = supported.includes(k);
        const name = agents.find((a) => a.kind === k)?.displayName ?? k;
        return (
          <span key={k} className={cx("plg-agent", !ok && "disabled")} title={ok ? undefined : t("This agent can't load plugins from HearthIDEA yet.")}>
            <Check on={value.includes(k)} disabled={!ok} onChange={(on) => onChange(on ? [...value, k] : value.filter((x) => x !== k))}
              label={<span className="row"><Icon name={agentIcon(k)} />{name}</span>} />
          </span>
        );
      })}
    </div>
  );
}

/** Fetched plugin waiting for the user's consent. */
function Consent({ preview, catalog, agents, onDone }: { preview: PluginPreview; catalog: PluginCatalog; agents: AgentInfo[]; onDone: (c?: PluginCatalog) => void }) {
  const t = useT();
  const [sel, setSel] = useState<AgentKind[]>(preview.installedVersion ? preview.installedAgents : catalog.supportedAgents);
  const [busy, setBusy] = useState(false);
  const caps = preview.capabilities;
  const install = async () => {
    setBusy(true);
    const c = await attempt(() => api.pluginInstall(preview.stagingId, sel), t("Can't install the plugin"));
    setBusy(false);
    if (c) {
      notify("info", `${preview.name} ${preview.installedVersion ? t("updated") : t("installed")}`, t("Applies to new agent sessions."));
      onDone(c);
    }
  };
  const cancel = () => {
    api.pluginPreviewDiscard(preview.stagingId).catch(() => {});
    onDone();
  };
  return (
    <div className="plg-consent">
      <div className={cx("banner rounded", caps.executes && !preview.previouslyApproved && "warning")}>
        <Icon name={caps.executes ? "warning" : "info"} />
        <span className="grow">
          {preview.previouslyApproved
            ? t("Same commands and servers as the version you approved.")
            : caps.executes
              ? t("This plugin runs commands and connects to servers. Review them before installing.")
              : t("This plugin only adds prompts: commands, subagents and skills.")}
        </span>
      </div>
      <div className="subtle small">
        {preview.version && <>v{preview.version} · </>}
        {preview.commit && <>{t("commit")} <code>{preview.commit.slice(0, 10)}</code> · </>}
        {preview.files} {t("files")}, {(preview.bytes / 1024).toFixed(0)} KB
      </div>
      <CapabilityList caps={caps} />
      <div className="plg-consent-agents">
        <span className="plg-cap-label">{t("Enable for")}</span>
        <AgentChecks value={sel} onChange={setSel} supported={catalog.supportedAgents} agents={agents} />
      </div>
      <div className="row">
        <Button variant="primary" disabled={busy} onClick={install}>
          {busy ? t("Installing…") : preview.installedVersion ? t("Update") : caps.executes ? t("Trust and Install") : t("Install")}
        </Button>
        <Button onClick={cancel} disabled={busy}>{t("Cancel")}</Button>
      </div>
      {preview.readme && <div className="plg-readme md-preview" dangerouslySetInnerHTML={{ __html: md(preview.readme) }} />}
    </div>
  );
}

function Detail({ entry, installed, catalog, agents, onCatalog }: { entry: PluginEntry; installed?: InstalledPlugin; catalog: PluginCatalog; agents: AgentInfo[]; onCatalog: (c: PluginCatalog) => void }) {
  const t = useT();
  const [preview, setPreview] = useState<PluginPreview | null>(null);
  const [loading, setLoading] = useState(false);
  useEffect(() => () => { if (preview) api.pluginPreviewDiscard(preview.stagingId).catch(() => {}); }, [preview]);
  useEffect(() => setPreview(null), [entry.id]);
  const fetchPreview = async () => {
    setLoading(true);
    const p = await attempt(() => api.pluginPreview(entry.marketplace, entry.name), t("Can't download the plugin"));
    setLoading(false);
    if (p) setPreview(p);
  };
  const action = !entry.supported ? null : !entry.installed ? t("Install…") : entry.updateAvailable ? t("Update…") : null;
  return (
    <div className="plg-detail">
      <div className="plg-head">
        <div className="plg-icon"><Icon name="plugin" size={32} /></div>
        <div className="col grow" style={{ minWidth: 0 }}>
          <div className="plg-title">{entry.displayName || entry.name}</div>
          <div className="subtle small">
            {entry.author && <>{entry.author} · </>}{entry.marketplace}
            {entry.version && <> · v{entry.version}</>}
            {entry.category && <> · {entry.category}</>}
          </div>
        </div>
        {action && !preview && <Button variant="primary" disabled={loading} onClick={fetchPreview}>{loading ? t("Downloading…") : action}</Button>}
        {entry.installed && !entry.updateAvailable && <span className="chip success"><Icon name="checkmark" />{t("Installed")}</span>}
      </div>
      {!entry.supported && entry.source.kind === "unsupported" && (
        <div className="banner rounded"><Icon name="info" /><span className="grow">{t("HearthIDEA can't install this plugin")} ({entry.source.description}).</span></div>
      )}
      <p className="plg-desc">{entry.description}</p>
      {entry.tags.length > 0 && <div className="row wrap">{entry.tags.map((x) => <span key={x} className="chip">{x}</span>)}</div>}
      <div className="subtle small">
        {entry.source.kind === "git" ? <>{entry.source.url}{entry.source.path ? ` › ${entry.source.path}` : ""}{entry.source.sha ? ` @ ${entry.source.sha.slice(0, 10)}` : ""}</> : entry.source.kind === "relative" ? <>{entry.marketplace} › {entry.source.path}</> : null}
      </div>
      {entry.homepage && <button className="link" style={{ alignSelf: "flex-start" }} onClick={() => openUrl(entry.homepage!)}><Icon name="external-link" /> {t("Homepage")}</button>}
      {preview ? (
        <Consent preview={preview} catalog={catalog} agents={agents} onDone={(c) => { setPreview(null); if (c) onCatalog(c); }} />
      ) : installed ? (
        <InstalledInfo plugin={installed} catalog={catalog} agents={agents} onCatalog={onCatalog} />
      ) : null}
    </div>
  );
}

function InstalledInfo({ plugin, catalog, agents, onCatalog }: { plugin: InstalledPlugin; catalog: PluginCatalog; agents: AgentInfo[]; onCatalog: (c: PluginCatalog) => void }) {
  const t = useT();
  const set = async (a: AgentKind[]) => { const c = await attempt(() => api.pluginSetAgents(plugin.id, a)); if (c) onCatalog(c); };
  const remove = async () => { const c = await attempt(() => api.pluginUninstall(plugin.id), t("Can't uninstall")); if (c) onCatalog(c); };
  return (
    <div className="plg-consent">
      {plugin.tampered && (
        <div className="banner rounded error"><Icon name="error" /><span className="grow">{t("The plugin's files changed after you approved them. It is not loaded until you reinstall it.")}</span></div>
      )}
      <div className="plg-consent-agents">
        <span className="plg-cap-label">{t("Enabled for")}</span>
        <AgentChecks value={plugin.agents} onChange={set} supported={catalog.supportedAgents} agents={agents} />
      </div>
      <CapabilityList caps={plugin.capabilities} />
      <div className="subtle small">
        {t("Installed")} {ago(plugin.installedAt)}{plugin.commit && <> · <code>{plugin.commit.slice(0, 10)}</code></>} · <span className="selectable">{plugin.dir}</span>
      </div>
      <div className="row"><Button onClick={remove}>{t("Uninstall")}</Button></div>
    </div>
  );
}

function Marketplaces({ catalog, onCatalog }: { catalog: PluginCatalog; onCatalog: (c: PluginCatalog) => void }) {
  const t = useT();
  const [source, setSource] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const run = async (key: string, f: () => Promise<PluginCatalog>, title: string) => {
    setBusy(key);
    const c = await attempt(f, title);
    setBusy(null);
    if (c) onCatalog(c);
    return c;
  };
  return (
    <div className="plg-markets">
      <div className="set-hint">{t("A marketplace is a Git repository or folder with a marketplace.json (Claude Code format). Plugins are installed into HearthIDEA's own store, never into ~/.claude.")}</div>
      <div className="list-editor">
        <div className="le-body">
          {catalog.marketplaces.map((m) => (
            <div key={m.name} className="le-row plg-market">
              <Icon name={m.local ? "folder-source" : "web"} />
              <div className="col grow" style={{ minWidth: 0 }}>
                <span><b>{m.name}</b> <span className="subtle small">{m.source}</span></span>
                <span className={cx("small", m.error ? "plg-error" : "subtle")}>
                  {m.error ?? `${m.pluginCount} ${t("plugins")}${m.owner ? ` · ${m.owner}` : ""} · ${t("updated")} ${ago(m.refreshed)}`}
                </span>
              </div>
              {!m.local && <IconButton icon="refresh" title={t("Refresh")} disabled={!!busy} onClick={() => run(m.name, () => api.pluginMarketplaceRefresh(m.name), t("Can't refresh the marketplace"))} />}
              <IconButton icon="delete" title={t("Remove")} disabled={!!busy} onClick={() => run(m.name, () => api.pluginMarketplaceRemove(m.name), t("Can't remove the marketplace"))} />
            </div>
          ))}
          {!catalog.marketplaces.length && <div className="le-empty">{t("No marketplaces")}</div>}
        </div>
        <div className="le-add">
          <input className="field grow" value={source} placeholder="owner/repo, https://…git, ~/folder" spellCheck={false}
            onChange={(e) => setSource(e.target.value)}
            onKeyDown={async (e) => { if (e.key === "Enter" && source.trim() && (await run("add", () => api.pluginMarketplaceAdd(source.trim()), t("Can't add the marketplace")))) setSource(""); }} />
          <Button small icon="add" disabled={!source.trim() || !!busy}
            onClick={async () => { if (await run("add", () => api.pluginMarketplaceAdd(source.trim()), t("Can't add the marketplace"))) setSource(""); }}>
            {busy === "add" ? t("Adding…") : t("Add")}
          </Button>
        </div>
      </div>
    </div>
  );
}

/** Settings › Plugins: agent plugins from marketplaces, like IntelliJ's plugin manager. */
export function PluginsPage() {
  const t = useT();
  const [catalog, setCatalog] = useState<PluginCatalog | null>(null);
  const [agents, setAgents] = useState<AgentInfo[]>([]);
  const [tab, setTab] = useState<"marketplace" | "installed" | "marketplaces">("marketplace");
  const [q, setQ] = useState("");
  const [category, setCategory] = useState("");
  const [sel, setSel] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  useEffect(() => {
    api.plugins().then(setCatalog).catch((e) => setError(String(e.message ?? e)));
    api.agentKinds().then(setAgents).catch(() => {});
  }, []);
  const categories = useMemo(() => [...new Set((catalog?.plugins ?? []).map((p) => p.category).filter(Boolean) as string[])].sort(), [catalog]);
  const visible = useMemo(() => {
    if (!catalog) return [];
    const terms = q.toLowerCase().split(/\s+/).filter(Boolean);
    const list = tab === "installed" ? catalog.plugins.filter((p) => p.installed) : catalog.plugins;
    // Installed plugins whose marketplace is gone still show under Installed.
    const orphans: PluginEntry[] = tab === "installed"
      ? catalog.installed.filter((i) => !catalog.plugins.some((p) => p.id === i.id)).map((i) => ({
        id: i.id, marketplace: i.marketplace, name: i.name, description: i.description, version: i.version, tags: [],
        source: { kind: "unsupported", description: t("marketplace removed") }, supported: false, installed: true, installedVersion: i.version, updateAvailable: false,
      }))
      : [];
    return [...list, ...orphans].filter((p) => {
      if (category && p.category !== category) return false;
      const hay = `${p.name} ${p.displayName ?? ""} ${p.description} ${p.author ?? ""} ${p.tags.join(" ")}`.toLowerCase();
      return terms.every((x) => hay.includes(x));
    }).sort((a, b) => Number(b.updateAvailable) - Number(a.updateAvailable) || a.name.localeCompare(b.name));
  }, [catalog, q, category, tab]);
  const updates = catalog?.plugins.filter((p) => p.updateAvailable).length ?? 0;
  const selected = visible.find((p) => p.id === sel) ?? null;
  const refreshAll = async () => {
    setRefreshing(true);
    const c = await attempt(() => api.pluginMarketplaceRefresh(), t("Can't refresh the marketplaces"));
    setRefreshing(false);
    if (c) setCatalog(c);
  };

  return (
    <div className="plg">
      <div className="plg-bar">
        <Tabs items={[
          { id: "marketplace" as const, label: t("Marketplace") },
          { id: "installed" as const, label: t("Installed"), badge: catalog?.installed.length ? <span className="tab-count">{catalog.installed.length}</span> : undefined },
          { id: "marketplaces" as const, label: t("Manage Marketplaces") },
        ]} value={tab} onChange={setTab} />
        <span className="grow" />
        {updates > 0 && <span className="chip warning">{updates} {t("updates")}</span>}
        <IconButton icon="refresh" title={t("Refresh Marketplaces")} disabled={refreshing || !catalog} onClick={refreshAll} />
      </div>
      {error ? <Empty title={t("Can't load plugins")}><span className="subtle">{error}</span></Empty>
        : !catalog ? <Empty title={t("Loading marketplaces…")} />
        : tab === "marketplaces" ? <Marketplaces catalog={catalog} onCatalog={setCatalog} />
        : (
          <div className="plg-main">
            <div className="plg-list">
              <div className="plg-filter">
                <SearchField value={q} onChange={setQ} placeholder={t("Search plugins")} />
                <select className="select" value={category} onChange={(e) => setCategory(e.target.value)}>
                  <option value="">{t("All categories")}</option>
                  {categories.map((c) => <option key={c} value={c}>{c}</option>)}
                </select>
              </div>
              <div className="plg-rows" role="listbox">
                {visible.map((p) => (
                  <div key={p.id} role="option" aria-selected={p.id === sel} className={cx("plg-row", p.id === sel && "selected", !p.supported && !p.installed && "muted")} onClick={() => setSel(p.id)}>
                    <Icon name="plugin" />
                    <div className="col grow" style={{ minWidth: 0 }}>
                      <span className="ellipsis">{p.displayName || p.name}</span>
                      <span className="subtle small ellipsis">{p.description}</span>
                    </div>
                    {p.updateAvailable ? <span className="chip warning">{t("Update")}</span> : p.installed ? <Icon name="checkmark" /> : null}
                  </div>
                ))}
                {!visible.length && <div className="le-empty">{tab === "installed" ? t("No plugins installed") : t("Nothing found")}</div>}
              </div>
            </div>
            <div className="plg-pane">
              {selected ? (
                <Detail key={selected.id} entry={selected} installed={catalog.installed.find((i) => i.id === selected.id)} catalog={catalog} agents={agents} onCatalog={setCatalog} />
              ) : (
                <Empty title={t("Select a plugin")}>
                  <span className="subtle">{t("Plugins add slash commands, subagents, skills, hooks and MCP servers to your agents. They run inside the agent's sandbox and apply to new sessions.")}</span>
                </Empty>
              )}
            </div>
          </div>
        )}
    </div>
  );
}
