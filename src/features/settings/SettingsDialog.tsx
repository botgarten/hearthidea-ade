import { kbd, isWindows } from "../../lib/platform";
import { useEffect, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { api, BREW_UPGRADE, type AgentInfo, type Jdk, type LspServerId, type LspServerStatus, type SandboxSettings, type UpdateInfo } from "../../lib/ipc";
import { updateAction } from "../../lib/mainMenu";
import { set, setPrefs, useStore, DEFAULT_PREFS } from "../../lib/store";
import { THEMES, resolveTheme } from "../../lib/themes";
import { attempt, notify } from "../../lib/actions";
import { Button, Check, Dialog, Icon, IconButton, SearchField, Toggle, cx, agentIcon, type IconName } from "../../ui";
import { useT } from "../../lib/i18n";
import { ViewCards } from "../whatsnew/ViewCards";
import { openWhatsNew } from "../whatsnew/whatsNew";
import { PluginsPage } from "./PluginsPage";
import { ImportExport } from "./ImportExport";
import { CopilotPage } from "./CopilotPage";

type Page =
  | "group:appearance" | "appearance" | "notifications" | "general" | "updates"
  | "keymap" | "plugins"
  | "group:editor" | "editor" | "font"
  | "group:languages" | "languageServers" | "jdk"
  | "group:tools" | "terminal" | "agents" | "copilot" | "sandbox" | "credentials";

interface PageDef { id: Page; label: string; icon?: IconName; children?: PageDef[]; keywords?: string[]; description?: string }

/** The page tree, laid out like IntelliJ's: groups with a description page and links. */
const TREE: PageDef[] = [
  {
    id: "group:appearance", label: "Appearance & Behavior",
    description: "Look and feel of HIDE: theme, fonts, notifications and how the IDE starts.",
    children: [
      { id: "appearance", label: "Appearance", keywords: ["view", "agents", "classic", "layout", "theme", "dark", "light", "storm", "solarized", "font", "compact", "size", "scroll"] },
      { id: "notifications", label: "Notifications", keywords: ["balloon", "attention", "popup", "agent"] },
      {
        id: "general", label: "System Settings", keywords: ["language", "deutsch", "english", "startup", "reopen", "project"],
        children: [{ id: "updates", label: "Updates", keywords: ["version", "check", "download", "nono"] }],
      },
    ],
  },
  { id: "keymap", label: "Keymap", keywords: ["shortcut", "keyboard", "key", "binding"] },
  { id: "plugins", label: "Plugins", keywords: ["marketplace", "extension", "install", "mcp", "skills", "hooks", "commands", "claude"] },
  {
    id: "group:editor", label: "Editor",
    description: "Configure the code editor: saving, line numbers, wrapping, indentation and fonts.",
    children: [
      { id: "editor", label: "General", keywords: ["save", "auto", "wrap", "line numbers", "whitespace", "tab", "indent", "caret"] },
      { id: "font", label: "Font", keywords: ["size", "family", "ligatures", "line height", "jetbrains mono"] },
    ],
  },
  {
    id: "group:languages", label: "Languages & Frameworks",
    description: "Language servers give the editor code completion for Java, JavaScript/TypeScript, Go, Rust and YAML.",
    children: [
      { id: "jdk", label: "Java (JDK)", keywords: ["java", "jdk", "java_home", "maven", "gradle", "build", "version", "sdk"] },
      { id: "languageServers", label: "Language Servers", keywords: ["lsp", "completion", "autocomplete", "java", "jdtls", "typescript", "javascript", "go", "gopls", "rust", "rust-analyzer", "yaml", "spring", "spring boot"] },
    ],
  },
  {
    id: "group:tools", label: "Tools",
    description: "Agents, the nono sandbox they run in, credentials they may use and the terminal.",
    children: [
      { id: "terminal", label: "Terminal", keywords: ["shell", "cursor", "blink", "scrollback", "font", "host"] },
      {
        id: "agents", label: "Agents", keywords: ["claude", "codex", "gemini", "default", "login", "journal", "experimental", "chat"],
        children: [{ id: "copilot", label: "GitHub Copilot CLI", keywords: ["copilot", "github", "model", "effort", "permissions", "urls", "memory", "mcp", "skills", "chat", "acp", "experimental"] }],
      },
      {
        id: "sandbox", label: "Sandbox", keywords: ["nono", "network", "domain", "port", "folder", "path", "file system", "git"],
        children: [{ id: "credentials", label: "Credentials", keywords: ["api key", "secret", "keychain", "proxy", "token", "env", "sandbox"] }],
      },
    ],
  },
];

const flatten = (ns: PageDef[]): PageDef[] => ns.flatMap((n) => [n, ...flatten(n.children ?? [])]);
const ALL = flatten(TREE);
const pathTo = (ns: PageDef[], id: Page): PageDef[] => {
  for (const n of ns) {
    if (n.id === id) return [n];
    const sub = pathTo(n.children ?? [], id);
    if (sub.length) return [n, ...sub];
  }
  return [];
};
/** Tree filtered by a query over titles and keywords (ancestors of matches are kept). */
function filterTree(ns: PageDef[], q: string, tr: (s: string) => string): PageDef[] {
  const terms = q.toLowerCase().split(/\s+/).filter(Boolean);
  if (!terms.length) return ns;
  const hit = (n: PageDef) => {
    const hay = [n.label, tr(n.label), ...(n.keywords ?? [])].map((x) => x.toLowerCase());
    return terms.every((term) => hay.some((h) => h.includes(term)));
  };
  return ns.flatMap((n) => {
    const children = filterTree(n.children ?? [], q, tr);
    return hit(n) || children.length ? [{ ...n, children }] : [];
  });
}

export function Section({ title, children, hint }: { title: string; hint?: string; children: React.ReactNode }) {
  return (
    <section className="set-section">
      <div className="set-sep"><span>{title}</span></div>
      {hint && <div className="set-hint">{hint}</div>}
      <div className="set-section-body">{children}</div>
    </section>
  );
}

export function Row({ label, hint, children }: { label: string; hint?: string; children: React.ReactNode }) {
  return (
    <div className="set-row">
      <div className="set-label">
        <span>{label}</span>
        {hint && <span className="set-hint">{hint}</span>}
      </div>
      <div className="set-control">{children}</div>
    </div>
  );
}

/** Editable list with an inline “add” field (Enter adds), per-row remove on hover. */
export function ListEditor<T>({ items, render, onAdd, onRemove, placeholder, validate, browse, empty }: {
  items: T[]; render: (x: T, i: number) => React.ReactNode; onAdd: (text: string) => void; onRemove: (i: number) => void;
  placeholder: string; validate?: (text: string) => string | null; browse?: () => Promise<string | null>; empty: string;
}) {
  const t = useT();
  const [text, setText] = useState("");
  const error = text.trim() && validate ? validate(text.trim()) : null;
  const add = (v = text) => {
    const x = v.trim();
    if (!x || (validate && validate(x))) return;
    onAdd(x);
    setText("");
  };
  return (
    <div className="list-editor">
      <div className="le-body">
        {!items.length && <div className="le-empty">{empty}</div>}
        {items.map((x, i) => (
          <div key={i} className="le-row">
            {render(x, i)}
            <IconButton icon="close" size="small" title={t("Remove")} className="le-remove" onClick={() => onRemove(i)} />
          </div>
        ))}
      </div>
      <div className="le-add">
        <input className={cx("field grow", error && "invalid")} value={text} placeholder={placeholder} spellCheck={false}
          onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === "Enter" && add()} />
        {browse && <Button small onClick={async () => { const p = await browse(); if (p) add(p); }}>{t("Browse…")}</Button>}
        <Button small icon="add" disabled={!text.trim() || !!error} onClick={() => add()}>{t("Add")}</Button>
      </div>
      {error && <div className="le-error">{error}</div>}
    </div>
  );
}

const DOMAIN = /^(\*\.)?([a-z0-9-]+\.)+[a-z]{2,}$|^localhost$/i;

function SandboxPage() {
  const t = useT();
  const root = useStore((s) => s.project?.root);
  const [s, setS] = useState<SandboxSettings | null>(null);
  const [dirty, setDirty] = useState(false);
  useEffect(() => { api.sandboxSettings().then(setS).catch(() => {}); }, []);
  if (!s) return null;
  const upd = (p: Partial<SandboxSettings>) => { setS({ ...s, ...p }); setDirty(true); };
  const save = async () => { if (await attempt(() => api.saveSandboxSettings(s), "Can't save the sandbox settings") !== undefined) { setDirty(false); notify("success", t("Sandbox settings saved"), t("They apply to new sessions and runs.")); } };
  const project = s.projects.find((p) => p.root === root);
  const pickFolder = async () => {
    const dir = await openDialog({ directory: true });
    return typeof dir === "string" ? dir : null;
  };
  const folderRow = (list: { path: string; write: boolean }[], setList: (l: { path: string; write: boolean }[]) => void) => (f: { path: string; write: boolean }, i: number) => (
    <>
      <Icon name="folder" size={14} />
      <span className="mono small ellipsis grow">{f.path}</span>
      <Check on={f.write} label={t("Write")} onChange={(w) => setList(list.map((x, j) => (j === i ? { ...x, write: w } : x)))} />
    </>
  );
  const projectFolders = project?.folders ?? [];
  const setProjectFolders = (folders: { path: string; write: boolean }[]) =>
    upd({ projects: s.projects.some((x) => x.root === root) ? s.projects.map((x) => (x.root === root ? { ...x, folders } : x)) : [...s.projects, { root: root!, folders }] });
  return (
    <>
      <Section title="nono Sandbox">
        <Row label={t("Run agents, terminals and builds in the sandbox")} hint={t("Strongly recommended. Without it agents can read and change everything your user account can.")}>
          <Toggle on={s.enabled} onChange={(v) => upd({ enabled: v })} />
        </Row>
        {!s.enabled && <div className="banner warning rounded"><Icon name="warning" /><span className="grow">{t("The sandbox is off. New sessions run without protection.")}</span></div>}
      </Section>
      <Section title={t("Network")} hint={t("Hosts and local ports sandboxed processes may reach, in addition to the agents' own APIs.")}>
        <div className="set-sub">{t("Allowed domains")}</div>
        <ListEditor items={s.domains} placeholder="registry.npmjs.org, *.example.com" empty={t("No additional domains.")}
          validate={(v) => (DOMAIN.test(v) ? (s.domains.includes(v) ? t("Already in the list") : null) : t("Not a valid domain"))}
          render={(d) => (<><Icon name="web" size={14} /><span className="mono small grow">{d}</span></>)}
          onAdd={(v) => upd({ domains: [...s.domains, v] })} onRemove={(i) => upd({ domains: s.domains.filter((_, j) => j !== i) })} />
        <div className="set-sub">{t("Local ports")}</div>
        <ListEditor items={s.ports} placeholder="5432" empty={t("No localhost ports.")}
          validate={(v) => { const n = Number(v); return Number.isInteger(n) && n > 0 && n < 65536 ? (s.ports.includes(n) ? t("Already in the list") : null) : t("Port between 1 and 65535"); }}
          render={(p) => (<><Icon name="ports" size={14} /><span className="mono small grow">localhost:{p}</span></>)}
          onAdd={(v) => upd({ ports: [...s.ports, Number(v)] })} onRemove={(i) => upd({ ports: s.ports.filter((_, j) => j !== i) })} />
      </Section>
      <Section title={t("File System")} hint={t("The project folder is always accessible. Add folders the sandbox may read (or write).")}>
        <div className="set-sub">{t("All projects")}</div>
        <ListEditor items={s.folders} placeholder="~/.m2 or /path/to/folder" empty={t("No additional folders.")} browse={pickFolder}
          validate={(v) => (/^(~|\/)/.test(v) ? null : t("Use an absolute path or ~/…"))}
          render={folderRow(s.folders, (folders) => upd({ folders }))}
          onAdd={(v) => upd({ folders: [...s.folders, { path: v, write: false }] })} onRemove={(i) => upd({ folders: s.folders.filter((_, j) => j !== i) })} />
        {root && (
          <>
            <div className="set-sub">{t("Only this project")} <span className="subtle mono">{root.replace(/^\/Users\/[^/]+/, "~")}</span></div>
            <ListEditor items={projectFolders} placeholder="~/shared-config" empty={t("No additional folders.")} browse={pickFolder}
              validate={(v) => (/^(~|\/)/.test(v) ? null : t("Use an absolute path or ~/…"))}
              render={folderRow(projectFolders, setProjectFolders)}
              onAdd={(v) => setProjectFolders([...projectFolders, { path: v, write: false }])} onRemove={(i) => setProjectFolders(projectFolders.filter((_, j) => j !== i))} />
          </>
        )}
      </Section>
      <Section title="Git">
        <Row label={t("Allow SSH for Git")} hint={t("Push and pull over ssh://. Gives the sandbox read access to ~/.ssh.")}><Toggle on={s.gitSSH} onChange={(v) => upd({ gitSSH: v })} /></Row>
        <Row label={t("Agents may read their login from the Keychain")}><Toggle on={s.agentKeychain} onChange={(v) => upd({ agentKeychain: v })} /></Row>
      </Section>
      <div className="set-apply">
        <span className="subtle small grow">{dirty ? t("Unsaved changes. They apply to new sessions, terminals and runs.") : ""}</span>
        <Button disabled={!dirty} onClick={() => api.sandboxSettings().then((x) => { setS(x); setDirty(false); })}>{t("Reset")}</Button>
        <Button variant="primary" disabled={!dirty} onClick={save}>{t("Apply")}</Button>
      </div>
    </>
  );
}

function JdkPage() {
  const t = useT();
  const root = useStore((s) => s.project?.root);
  const [s, setS] = useState<SandboxSettings | null>(null);
  const [jdks, setJdks] = useState<Jdk[]>([]);
  const [defaultJdk, setDefaultJdk] = useState<string | null>(null);
  useEffect(() => {
    api.sandboxSettings().then(setS).catch(() => {});
    api.installedJdks().then(setJdks).catch(() => {});
    api.defaultJdk().then(setDefaultJdk).catch(() => {});
  }, []);
  if (!s) return null;
  if (!root) return <div className="subtle">{t("Open a project to choose its JDK.")}</div>;
  const label = (j: Jdk) => `${j.version ? `Java ${j.version}` : j.name}${j.version && j.name ? ` · ${j.name}` : ""}`;
  const chosen = s.projects.find((p) => p.root === root)?.jdk ?? "";
  const defaultInfo = defaultJdk ? jdks.find((j) => j.home === defaultJdk) : undefined;
  const choose = async (jdk: string) => {
    const projects = s.projects.some((x) => x.root === root)
      ? s.projects.map((x) => (x.root === root ? { ...x, jdk: jdk || null } : x))
      : [...s.projects, { root, folders: [], jdk: jdk || null }];
    const next = { ...s, projects };
    if (await attempt(() => api.saveSandboxSettings(next), "Can't save the JDK") !== undefined) setS(next);
  };
  return (
    <Section title={t("JDK for builds")} hint={t("Used for Maven and Gradle runs in this project, with or without the sandbox. Without a choice HIDE uses JAVA_HOME of your login shell, otherwise the default of the build tool.")}>
      <div className="set-sub"><span className="subtle mono">{root.replace(/^\/Users\/[^/]+/, "~")}</span></div>
      <Row label={t("JDK")} hint={defaultJdk ? `JAVA_HOME: ${defaultInfo ? label(defaultInfo) : defaultJdk}` : undefined}>
        <select className="select" style={{ width: 260 }} value={chosen} onChange={(e) => choose(e.target.value)}>
          <option value="">{t("Default")}</option>
          {chosen && !jdks.some((j) => j.home === chosen) && <option value={chosen}>{chosen}</option>}
          {jdks.map((j) => <option key={j.home} value={j.home}>{label(j)}</option>)}
        </select>
      </Row>
    </Section>
  );
}

function CredentialsPage() {
  const t = useT();
  const [s, setS] = useState<SandboxSettings | null>(null);
  const [stored, setStored] = useState<Record<string, boolean>>({});
  const [form, setForm] = useState({ name: "", upstream: "", secret: "", basic: false, user: "" });
  const [editing, setEditing] = useState<string | null>(null);
  const [secret, setSecret] = useState("");
  const load = async () => {
    const x = await api.sandboxSettings();
    setS(x);
    const r: Record<string, boolean> = {};
    for (const c of x.credentials) r[c.name] = await api.credentialExists(c.name).catch(() => false);
    setStored(r);
  };
  useEffect(() => { load(); }, []);
  if (!s) return null;
  const save = (credentials: SandboxSettings["credentials"]) => attempt(() => api.saveSandboxSettings({ ...s, credentials })).then(load);
  const nameOk = /^[A-Z_][A-Z0-9_]*$/.test(form.name) && !s.credentials.some((c) => c.name === form.name);
  // Basic auth only works through the proxy, and the secret needs the user with it.
  const basicOk = !form.basic || (!!form.upstream.trim() && !!form.user.trim() && !form.user.includes(":"));
  const add = async () => {
    const upstream = form.upstream.trim();
    const value = form.secret && form.basic ? `${form.user.trim()}:${form.secret.trim()}` : form.secret;
    await save([...s.credentials, { name: form.name, mode: upstream ? "proxy" : "env", upstream, header: "Authorization", format: "Bearer {}", enabled: true, basic: form.basic }]);
    if (value) await attempt(() => api.credentialSet(form.name, value));
    setForm({ name: "", upstream: "", secret: "", basic: false, user: "" });
    load();
  };
  return (
    <>
      <Section title={t("Credentials")} hint={t("API keys stay in the macOS Keychain. With an upstream URL the sandbox injects them through nono's proxy, so agents never see the secret.")}>
        <div className="list-editor">
          <div className="le-body">
            {!s.credentials.length && <div className="le-empty">{t("No credentials.")}</div>}
            {s.credentials.map((c, i) => (
              <div key={c.name} className="le-row tall">
                <Icon name="locked" size={14} />
                <div className="col grow">
                  <span className="mono small">{c.name}</span>
                  <span className="small subtle ellipsis">{c.mode === "proxy" ? `${t("Proxy")}${c.basic ? " · Basic" : ""} → ${c.upstream ?? ""}` : t("Environment variable")}</span>
                </div>
                {editing === c.name ? (
                  <>
                    <input className="field" type="password" autoFocus style={{ width: 200 }} placeholder={c.basic ? t("email:API token") : t("Secret")} value={secret} onChange={(e) => setSecret(e.target.value)}
                      onKeyDown={(e) => { if (e.key === "Enter" && secret && (!c.basic || secret.includes(":"))) { attempt(() => api.credentialSet(c.name, secret)).then(load); setEditing(null); setSecret(""); } if (e.key === "Escape") { e.stopPropagation(); setEditing(null); } }} />
                    <Button small variant="primary" disabled={!secret || (!!c.basic && !secret.includes(":"))} onClick={() => { attempt(() => api.credentialSet(c.name, secret)).then(load); setEditing(null); setSecret(""); }}>{t("Save")}</Button>
                  </>
                ) : (
                  <>
                    <span className={cx("chip", stored[c.name] ? "success" : "warning")}>{stored[c.name] ? t("Stored") : t("Missing")}</span>
                    <Button small onClick={() => { setEditing(c.name); setSecret(""); }}>{stored[c.name] ? t("Replace…") : t("Set…")}</Button>
                  </>
                )}
                <Toggle on={c.enabled} onChange={(v) => save(s.credentials.map((x, j) => (j === i ? { ...x, enabled: v } : x)))} />
                <IconButton icon="close" size="small" className="le-remove" title={t("Remove")} onClick={() => { api.credentialDelete(c.name).catch(() => {}); save(s.credentials.filter((_, j) => j !== i)); }} />
              </div>
            ))}
          </div>
        </div>
      </Section>
      <Section title={t("Add Credential")}>
        <div className="form-grid">
          <label>{t("Variable")}</label>
          <input className={cx("field mono", form.name && !nameOk && "invalid")} placeholder="OPENAI_API_KEY" value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value.toUpperCase() })} />
          <label>{t("Upstream URL")}</label>
          <input className="field mono" placeholder={t("https://api.example.com (empty = plain environment variable)")} value={form.upstream} onChange={(e) => setForm({ ...form, upstream: e.target.value })} />
          <label>{t("Authentication")}</label>
          <select className="select" value={form.basic ? "basic" : "bearer"} onChange={(e) => setForm({ ...form, basic: e.target.value === "basic" })}>
            <option value="bearer">{t("Token (Bearer)")}</option>
            <option value="basic">{t("Email and API token (Basic, e.g. Atlassian Cloud)")}</option>
          </select>
          {form.basic && (
            <>
              <label>{t("Email")}</label>
              <input className="field" spellCheck={false} placeholder="name@example.com" value={form.user} onChange={(e) => setForm({ ...form, user: e.target.value })} />
              <span />
              <span className="small subtle">{t("Needs an upstream URL. Agents call")} <code>{form.name || "NAME"}_BASE_URL</code> {t("and send")} <code>{form.name || "NAME"}</code> {t("as the Basic auth password.")}</span>
            </>
          )}
          <label>{t("Secret")}</label>
          <input className="field" type="password" placeholder={t("stored in the Keychain")} value={form.secret} onChange={(e) => setForm({ ...form, secret: e.target.value })} />
          <span />
          <div><Button variant="primary" small icon="add" disabled={!nameOk || !basicOk} onClick={add}>{t("Add")}</Button></div>
        </div>
      </Section>
    </>
  );
}

function AgentsPage() {
  const t = useT();
  const prefs = useStore((s) => s.prefs);
  const [agents, setAgents] = useState<AgentInfo[]>([]);
  useEffect(() => { api.agentKinds().then(setAgents).catch(() => {}); }, []);
  return (
    <>
      <Section title={t("Installed Agents")}>
        <div className="list-editor">
          <div className="le-body">
            {agents.filter((a) => a.kind !== "shell").map((a) => (
              <div key={a.kind} className="le-row tall">
                <Icon name={agentIcon(a.kind)} size={20} />
                <div className="col grow">
                  <span>{a.displayName} {prefs.defaultAgent === a.kind && <span className="chip" style={{ height: 16 }}>{t("Default")}</span>}</span>
                  <span className="small subtle mono ellipsis selectable">{a.installed ? a.path : a.installHint}</span>
                </div>
                {a.installed ? (
                  <>
                    {prefs.defaultAgent !== a.kind && <Button small onClick={() => setPrefs({ defaultAgent: a.kind })}>{t("Make Default")}</Button>}
                    {a.canLogin && <Button small onClick={() => set({ settingsOpen: null, dialog: { kind: "startAgent", data: { kind: a.kind, login: true } } })}>{t("Log In…")}</Button>}
                  </>
                ) : <span className="chip warning">{t("Not installed")}</span>}
              </div>
            ))}
          </div>
        </div>
      </Section>
      <Section title={t("Behaviour")}>
        <Row label={t("Journal")} hint={t("Agents record plan, decisions and questions (Journal tool window).")}>
          <Toggle on={prefs.journal} onChange={(v) => { setPrefs({ journal: v }); api.agentSetJournal(v).catch(() => {}); }} />
        </Row>
      </Section>
      <Section title={t("Experimental")}>
        <Row label={t("Native chat for GitHub Copilot CLI")} hint={t("New Copilot sessions open as a chat window with model, mode and approvals instead of a terminal. The CLI runs in the nono sandbox as before (Agent Client Protocol). Each session can switch between chat and terminal.")}>
          <Toggle on={prefs.copilotChat} onChange={(v) => setPrefs({ copilotChat: v })} />
        </Row>
        <Row label={t("Native chat for Claude Code")} hint={t("New Claude Code sessions open as a chat window with model, effort, mode, approvals and questions. Claude runs in the nono sandbox as before and keeps its sessions, so you can switch to the terminal and back.")}>
          <Toggle on={prefs.claudeChat} onChange={(v) => setPrefs({ claudeChat: v })} />
        </Row>
        <Row label={t("Native chat for Codex")} hint={t("New Codex sessions open as a chat window with model, effort, mode, approvals and diffs. Codex runs in the nono sandbox as before and keeps its sessions, so you can switch to the terminal and back.")}>
          <Toggle on={prefs.codexChat} onChange={(v) => setPrefs({ codexChat: v })} />
        </Row>
      </Section>
    </>
  );
}

const LSP_ICON: Record<LspServerId, IconName> = { java: "file-java", typescript: "file-ts", go: "file-go", rust: "file-rust", yaml: "file-yaml", spring: "spring" };

function LanguageServersPage() {
  const t = useT();
  const [servers, setServers] = useState<LspServerStatus[] | null>(null);
  const [busy, setBusy] = useState<LspServerId | null>(null);
  useEffect(() => { attempt(() => api.lspServers(), t("Can't read the language servers")).then((s) => s && setServers(s)); }, []);
  const run = async (id: LspServerId, op: () => Promise<LspServerStatus>, title: string, done?: string) => {
    setBusy(id);
    const s = await attempt(op, title);
    setBusy(null);
    if (!s) return;
    setServers((list) => list?.map((x) => (x.id === id ? s : x)) ?? null);
    if (done) notify("success", done, s.name);
  };
  return (
    <Section title={t("Language Servers")} hint={t("Code completion in the editor comes from these servers. HIDE starts them on the host when you open a file of their language. Servers installed here live in HIDE's own folder; servers on your PATH are used otherwise.")}>
      <div className="list-editor">
        <div className="le-body">
          {!servers && <div className="le-empty">{t("Loading…")}</div>}
          {servers?.map((s) => (
            <div key={s.id} className="le-row tall">
              <Icon name={LSP_ICON[s.id]} size={20} />
              <div className="col grow" style={{ minWidth: 0 }}>
                <span>{s.languages} <span className="subtle small">· {s.name}</span></span>
                <span className="small subtle mono ellipsis selectable" title={s.path ?? s.hint}>{s.path ?? t(s.hint)}</span>
                {s.problem && <span className="small plg-error">{t(s.problem)}</span>}
              </div>
              {busy === s.id ? (
                <span className="row subtle small"><Icon name="refresh" className="spin" />{t("Installing…")}</span>
              ) : (
                <>
                  {s.path ? <span className={cx("chip", "success")}>{s.managed ? t("Installed") : t("On PATH")}</span> : <span className="chip warning">{t("Not installed")}</span>}
                  {s.managed && <Button small disabled={!!busy} onClick={() => run(s.id, () => api.lspUninstall(s.id), t("Can't remove the language server"))}>{t("Remove")}</Button>}
                  <Button small variant={s.path ? "secondary" : "primary"} disabled={!!busy}
                    onClick={() => run(s.id, () => api.lspInstall(s.id), t("Can't install the language server"), t("Language server installed"))}>
                    {s.managed ? t("Update") : t("Install")}
                  </Button>
                </>
              )}
            </div>
          ))}
        </div>
      </div>
      <Row label={t("Restart language servers")} hint={t("Stops all running servers; they start again with the next edit.")}>
        <Button onClick={() => attempt(() => api.lspRestart())}>{t("Restart")}</Button>
      </Row>
    </Section>
  );
}

function UpdatesPage() {
  const t = useT();
  const prefs = useStore((s) => s.prefs);
  const [info, setInfo] = useState<{ version: string; nonoVersion: string; nono?: string | null } | null>(null);
  const [upd, setUpd] = useState<UpdateInfo | null>(null);
  useEffect(() => { api.appInfo().then(setInfo).catch(() => {}); }, []);
  return (
    <Section title={t("Updates")}>
      <Row label={`HIDE ${info?.version ?? ""}`} hint={`${isWindows ? "AppContainer" : `nono ${info?.nonoVersion ?? ""}`} ${info?.nono ? `· ${info.nono}` : `· ${t("not found")}`}`}>
        <Button onClick={() => openWhatsNew()}>{t("What's New…")}</Button>
        <Button onClick={() => attempt(() => api.checkUpdate()).then((u) => u && setUpd(u))}>{t("Check Now")}</Button>
      </Row>
      {upd && (upd.available ? (
        <div className="banner rounded"><Icon name="info" /><span className="grow">{t("Version")} {upd.latest} {t("is available")}.{upd.homebrew && <> {t("Update with Homebrew:")} <code>{BREW_UPGRADE}</code></>}</span><Button small variant="primary" onClick={updateAction(upd).run}>{updateAction(upd).label}</Button></div>
      ) : <div className="subtle">{t("HIDE is up to date.")}</div>)}
      <Row label={t("Check for updates on start")}><Toggle on={prefs.checkUpdates} onChange={(v) => setPrefs({ checkUpdates: v })} /></Row>
    </Section>
  );
}

const KEYMAP: { group: string; items: [string, string][] }[] = [
  { group: "General", items: [["Settings…", "⌘,"], ["Search Everywhere", "⇧⇧"], ["Find Action…", "⌘⇧A"], ["Switch between Agents and Classic View", "⌥⌘A"], ["Open Project…", "⌘O"], ["Close Tab", "⌘W"]] },
  { group: "Navigation", items: [["Go to File…", "⌘⇧O"], ["Go to Symbol…", "⌘⌥O"], ["Recent Files", "⌘E"], ["Go to Declaration", "⌘B"], ["Find Usages", "⌥F7"], ["Find in Files…", "⌘⇧F"]] },
  { group: "Agents", items: [["New Agent Session…", "⌃⇧A"], ["Switch Session…", "⌃⇥"], ["All Sessions…", "⌘⇧E"], ["Agent Chat", "⌘⇧C"], ["Agents", "⌘2"]] },
  { group: "Tool Windows", items: [["Project", "⌘1"], ["Commit", "⌘0"], ["Find", "⌘3"], ["Run", "⌘4"], ["Services", "⌘8"], ["Git", "⌘9"], ["Terminal", "⌥F12"], ["Maximize Tool Window", "⌘⇧."], ["Hide Tool Window", "⇧Esc"], ["Back to Editor", "Esc"]] },
  { group: "Version Control", items: [["Commit…", "⌘K"], ["Update Project…", "⌘T"], ["Next Change", "F7"], ["Previous Change", "⇧F7"]] },
  { group: "Editor", items: [["Save", "⌘S"], ["Duplicate Line", "⌘D"], ["Delete Line", "⌘⌫"], ["Find", "⌘F"], ["Rename Symbol…", "⇧F6"], ["Reformat File", "⌥⌘L"], ["Basic Completion", "⌃Space"], ["Undo", "⌘Z"], ["Redo", "⌘⇧Z"]] },
];

function KeymapPage() {
  const t = useT();
  const [q, setQ] = useState("");
  const ql = q.toLowerCase();
  const groups = KEYMAP.map((g) => ({ ...g, items: g.items.filter(([a, k]) => !ql || a.toLowerCase().includes(ql) || t(a).toLowerCase().includes(ql) || k.toLowerCase().includes(ql)) })).filter((g) => g.items.length);
  return (
    <>
      <Row label={t("Keymap")}>
        <select className="select" style={{ width: 220 }} value="macos" onChange={() => {}}><option value="macos">macOS (IntelliJ)</option></select>
      </Row>
      <div className="keymap">
        <SearchField value={q} onChange={setQ} placeholder={t("Search actions or shortcuts")} />
        <div className="keymap-list">
          {groups.map((g) => (
            <div key={g.group}>
              <div className="keymap-group"><Icon name="folder" /> {t(g.group)}</div>
              {g.items.map(([a, k]) => (
                <div key={a} className="keymap-row"><span>{t(a)}</span><kbd>{kbd(k)}</kbd></div>
              ))}
            </div>
          ))}
          {!groups.length && <div className="le-empty">{t("Nothing found")}</div>}
        </div>
      </div>
    </>
  );
}

function NumberSelect({ value, options, onChange, suffix }: { value: number; options: number[]; onChange: (v: number) => void; suffix?: string }) {
  return (
    <select className="select" style={{ width: 110 }} value={value} onChange={(e) => onChange(Number(e.target.value))}>
      {options.map((o) => <option key={o} value={o}>{o}{suffix ?? ""}</option>)}
    </select>
  );
}

function AppearancePage() {
  const t = useT();
  const prefs = useStore((s) => s.prefs);
  const sys = resolveTheme("system");
  return (
    <>
      <Section title={t("View")}>
        <ViewCards />
      </Section>
      <Section title={t("Theme")}>
        <div className="theme-grid">
          {[...THEMES, null].map((th) => {
            const id = th?.id ?? "system";
            const sw = th?.swatch ?? sys.swatch;
            return (
              <button key={id} className={cx("theme-card", prefs.theme === id && "selected")} onClick={() => setPrefs({ theme: id })}>
                <span className="theme-preview" style={{ background: sw[0] }}>
                  <span className="tp-island" style={{ background: sw[1] }}>
                    <span className="tp-line" style={{ background: sw[4], width: "38%" }} />
                    <span className="tp-line" style={{ background: sw[3], width: "62%", opacity: 0.55 }} />
                    <span className="tp-line" style={{ background: sw[5], width: "48%" }} />
                    <span className="tp-line" style={{ background: sw[3], width: "30%", opacity: 0.55 }} />
                  </span>
                  <span className="tp-side" style={{ background: sw[1] }}><span className="tp-sel" style={{ background: sw[2] }} /></span>
                  {!th && <span className="tp-half" />}
                </span>
                <span className="theme-name">{th ? th.name : t("Sync with OS")}</span>
              </button>
            );
          })}
        </div>
      </Section>
      <Section title={t("UI Options")}>
        <Row label={t("Font size")} hint={t("Size of menus, tool windows and dialogs.")}>
          <NumberSelect value={prefs.uiFontSize} options={[11, 12, 13, 14, 15, 16]} suffix=" px" onChange={(v) => setPrefs({ uiFontSize: v })} />
        </Row>
        <Row label={t("Compact mode")} hint={t("Smaller rows, toolbars and tabs.")}><Toggle on={prefs.compact} onChange={(v) => setPrefs({ compact: v })} /></Row>
        <Row label={t("Names in the tool window stripes")} hint={t("Shows each tool window's name below its icon.")}><Toggle on={prefs.stripeLabels} onChange={(v) => setPrefs({ stripeLabels: v })} /></Row>
        <Row label={t("Smooth scrolling")}><Toggle on={prefs.smoothScroll} onChange={(v) => setPrefs({ smoothScroll: v })} /></Row>
      </Section>
    </>
  );
}

function NotificationsPage() {
  const t = useT();
  const prefs = useStore((s) => s.prefs);
  return (
    <>
      <Section title={t("Balloons")}>
        <Row label={t("Show balloon notifications")} hint={t("Errors are always shown. Everything stays in the Notifications tool window.")}>
          <Toggle on={prefs.balloons} onChange={(v) => setPrefs({ balloons: v })} />
        </Row>
      </Section>
      <Section title={t("Agents")}>
        <Row label={t("System notification when an agent needs input")} hint={t("Only while HIDE is in the background.")}>
          <Toggle on={prefs.notifyAttention} onChange={(v) => setPrefs({ notifyAttention: v })} />
        </Row>
      </Section>
    </>
  );
}

function GeneralPage() {
  const t = useT();
  const prefs = useStore((s) => s.prefs);
  return (
    <>
      <Section title={t("Language")}>
        <Row label={t("Language")} hint={t("Applies immediately.")}>
          <select className="select" style={{ width: 180 }} value={prefs.lang} onChange={(e) => setPrefs({ lang: e.target.value as "en" | "de" })}>
            <option value="en">English</option>
            <option value="de">Deutsch</option>
          </select>
        </Row>
      </Section>
      <Section title={t("Project")}>
        <Row label={t("Reopen last project on startup")}><Toggle on={prefs.reopenProject} onChange={(v) => setPrefs({ reopenProject: v })} /></Row>
      </Section>
    </>
  );
}

function EditorGeneralPage() {
  const t = useT();
  const prefs = useStore((s) => s.prefs);
  return (
    <>
      <Section title={t("Saving")}>
        <Row label={t("Save files automatically")} hint={t("After a short pause, when the editor loses focus and when the tab closes.")}><Toggle on={prefs.autoSave} onChange={(v) => setPrefs({ autoSave: v })} /></Row>
      </Section>
      <Section title={t("Appearance")}>
        <Row label={t("Show line numbers")}><Toggle on={prefs.lineNumbers} onChange={(v) => setPrefs({ lineNumbers: v })} /></Row>
        <Row label={t("Highlight current line")}><Toggle on={prefs.highlightLine} onChange={(v) => setPrefs({ highlightLine: v })} /></Row>
        <Row label={t("Show whitespaces")}><Toggle on={prefs.showWhitespace} onChange={(v) => setPrefs({ showWhitespace: v })} /></Row>
        <Row label={t("Soft-wrap long lines")}><Toggle on={prefs.wordWrap} onChange={(v) => setPrefs({ wordWrap: v })} /></Row>
      </Section>
      <Section title={t("Indentation")}>
        <Row label={t("Tab size")} hint={t("Also used as the indent when pressing Tab.")}>
          <NumberSelect value={prefs.tabSize} options={[2, 3, 4, 8]} onChange={(v) => setPrefs({ tabSize: v })} />
        </Row>
      </Section>
    </>
  );
}

const EDITOR_FONTS = ["JetBrains Mono", "SF Mono", "Menlo", "Monaco", "Fira Code", "Source Code Pro", "Cascadia Code", "IBM Plex Mono"];

function FontPage() {
  const t = useT();
  const prefs = useStore((s) => s.prefs);
  return (
    <>
      <Section title={t("Font")}>
        <Row label={t("Font")}>
          <select className="select" style={{ width: 220 }} value={prefs.editorFont} onChange={(e) => setPrefs({ editorFont: e.target.value })}>
            {EDITOR_FONTS.map((f) => <option key={f} value={f}>{f}</option>)}
          </select>
        </Row>
        <Row label={t("Size")}><NumberSelect value={prefs.editorFontSize} options={[10, 11, 12, 13, 14, 15, 16, 18, 20, 24]} onChange={(v) => setPrefs({ editorFontSize: v })} /></Row>
        <Row label={t("Line height")}><NumberSelect value={prefs.editorLineHeight} options={[1.2, 1.4, 1.5, 1.6, 1.7, 1.8, 2]} onChange={(v) => setPrefs({ editorLineHeight: v })} /></Row>
        <Row label={t("Enable ligatures")}><Toggle on={prefs.ligatures} onChange={(v) => setPrefs({ ligatures: v })} /></Row>
      </Section>
      <Section title={t("Preview")}>
        <pre className="font-preview">{`// ${t("The quick brown fox jumps over the lazy dog")}
fun main() {
    val vouchers = listOf("SPRING-10", "VIP-25")
    if (vouchers.size >= 2 && total != 0) println("-> ok")
}`}</pre>
      </Section>
    </>
  );
}

function TerminalPage() {
  const t = useT();
  const prefs = useStore((s) => s.prefs);
  return (
    <>
      <Section title={t("Terminal")}>
        <Row label={t("Open terminals without sandbox")} hint={t("Terminal tool window only; agents are not affected.")}><Toggle on={prefs.terminalOnHost} onChange={(v) => setPrefs({ terminalOnHost: v })} /></Row>
      </Section>
      <Section title={t("Appearance")} hint={t("Also applies to agent sessions in the Agent Chat.")}>
        <Row label={t("Font size")}><NumberSelect value={prefs.terminalFontSize} options={[10, 11, 12, 13, 14, 15, 16, 18]} onChange={(v) => setPrefs({ terminalFontSize: v })} /></Row>
        <Row label={t("Blinking cursor")}><Toggle on={prefs.terminalCursorBlink} onChange={(v) => setPrefs({ terminalCursorBlink: v })} /></Row>
        <Row label={t("Scrollback")} hint={t("Lines kept per terminal.")}>
          <NumberSelect value={prefs.terminalScrollback} options={[1000, 5000, 10000, 50000, 100000]} onChange={(v) => setPrefs({ terminalScrollback: v })} />
        </Row>
      </Section>
    </>
  );
}

function GroupPage({ node, go }: { node: PageDef; go: (p: Page) => void }) {
  const t = useT();
  return (
    <div className="set-group-page">
      {node.description && <p>{t(node.description)}</p>}
      <div className="set-group-links">
        {node.children?.map((c) => <button key={c.id} className="link" onClick={() => go(c.id)}>{t(c.label)}</button>)}
      </div>
    </div>
  );
}

function TreeRows({ nodes, depth, page, go, collapsed, toggle }: {
  nodes: PageDef[]; depth: number; page: Page; go: (p: Page) => void; collapsed: Set<Page>; toggle: (p: Page) => void;
}) {
  const t = useT();
  return (
    <>
      {nodes.map((n) => {
        const kids = n.children?.length ? n.children : null;
        const open = kids && !collapsed.has(n.id);
        return (
          <div key={n.id}>
            <div className={cx("set-tree-row", page === n.id && "selected", depth === 0 && "top")} style={{ paddingLeft: 8 + depth * 16 }} onClick={() => go(n.id)}>
              {kids ? (
                <span className="set-tree-toggle" onClick={(e) => { e.stopPropagation(); toggle(n.id); }}>
                  <Icon name={open ? "chevron-down" : "chevron-right"} />
                </span>
              ) : <span className="set-tree-toggle" />}
              <span className="set-tree-label">{t(n.label)}</span>
            </div>
            {open && <TreeRows nodes={kids} depth={depth + 1} page={page} go={go} collapsed={collapsed} toggle={toggle} />}
          </div>
        );
      })}
    </>
  );
}

/** Settings (⌘,): IntelliJ-style dialog with a page tree, breadcrumb and searchable pages. */
export function SettingsDialog({ initial }: { initial: string }) {
  const t = useT();
  const [page, setPage] = useState<Page>((ALL.find((p) => p.id === initial)?.id ?? "appearance") as Page);
  const [q, setQ] = useState("");
  const [collapsed, setCollapsed] = useState<Set<Page>>(new Set());
  const [history, setHistory] = useState<{ list: Page[]; at: number }>({ list: [page], at: 0 });
  const close = () => set({ settingsOpen: null });
  // Bumped after an import so the open page loads the new settings.
  const [imported, setImported] = useState(0);
  const tree = filterTree(TREE, q, t);
  const go = (p: Page) => {
    setPage(p);
    setHistory((h) => (h.list[h.at] === p ? h : { list: [...h.list.slice(0, h.at + 1), p], at: h.at + 1 }));
  };
  const step = (d: number) => {
    const at = history.at + d;
    if (at < 0 || at >= history.list.length) return;
    setHistory({ ...history, at });
    setPage(history.list[at]);
  };
  // Typing in the search jumps to the first matching page.
  useEffect(() => {
    if (!q) return;
    const first = flatten(tree).find((n) => !n.id.startsWith("group:")) ?? flatten(tree)[0];
    if (first && !flatten(tree).some((n) => n.id === page)) setPage(first.id);
  }, [q]);
  const crumbs = pathTo(TREE, page);
  const node = crumbs[crumbs.length - 1];
  const reset = () => {
    const keys: Partial<Record<Page, (keyof typeof DEFAULT_PREFS)[]>> = {
      appearance: ["view", "theme", "uiFontSize", "compact", "smoothScroll", "stripeLabels", "stripeHidden"],
      notifications: ["balloons", "notifyAttention"],
      general: ["lang", "reopenProject"],
      editor: ["autoSave", "lineNumbers", "highlightLine", "showWhitespace", "wordWrap", "tabSize"],
      font: ["editorFont", "editorFontSize", "editorLineHeight", "ligatures"],
      terminal: ["terminalOnHost", "terminalFontSize", "terminalCursorBlink", "terminalScrollback"],
    };
    const k = keys[page];
    if (k) setPrefs(Object.fromEntries(k.map((x) => [x, DEFAULT_PREFS[x]])));
  };
  const resettable = ["appearance", "notifications", "general", "editor", "font", "terminal"].includes(page);
  return (
    <Dialog title={t("Settings")} onClose={close} className="settings" bodyClassName="settings-body"
      footer={<><ImportExport onImported={() => setImported((n) => n + 1)} /><span className="set-footer-note">{page === "sandbox" ? t("Changes on this page apply with “Apply”.") : t("Changes apply immediately.")}</span><span className="grow" /><Button variant="primary" onClick={close}>OK</Button></>}>
      <nav className="settings-nav">
        <SearchField value={q} onChange={setQ} placeholder={t("Search settings")} autoFocus />
        <div className="settings-tree">
          <TreeRows nodes={tree} depth={0} page={page} go={go} collapsed={q ? new Set() : collapsed}
            toggle={(p) => setCollapsed((c) => { const n = new Set(c); if (n.has(p)) n.delete(p); else n.add(p); return n; })} />
          {!tree.length && <div className="le-empty">{t("Nothing found")}</div>}
        </div>
      </nav>
      <div className="settings-page">
        <div className="settings-crumb">
          <span className="crumbs">
            {crumbs.map((c, i) => (
              <span key={c.id} className="crumb">
                {i > 0 && <span className="crumb-sep">›</span>}
                {i < crumbs.length - 1 ? <button className="crumb-link" onClick={() => go(c.id)}>{t(c.label)}</button> : <span>{t(c.label)}</span>}
              </span>
            ))}
          </span>
          <span className="grow" />
          {resettable && <button className="link" onClick={reset}>{t("Reset")}</button>}
          <IconButton icon="chevron-left" title={t("Back")} disabled={history.at === 0} onClick={() => step(-1)} />
          <IconButton icon="chevron-right" title={t("Forward")} disabled={history.at >= history.list.length - 1} onClick={() => step(1)} />
        </div>
        <div key={imported} className={cx("settings-content", page === "plugins" && "flush")}>
          {page.startsWith("group:") && node && <GroupPage node={node} go={go} />}
          {page === "appearance" && <AppearancePage />}
          {page === "notifications" && <NotificationsPage />}
          {page === "general" && <GeneralPage />}
          {page === "updates" && <UpdatesPage />}
          {page === "keymap" && <KeymapPage />}
          {page === "plugins" && <PluginsPage />}
          {page === "editor" && <EditorGeneralPage />}
          {page === "font" && <FontPage />}
          {page === "languageServers" && <LanguageServersPage />}
          {page === "jdk" && <JdkPage />}
          {page === "terminal" && <TerminalPage />}
          {page === "agents" && <AgentsPage />}
          {page === "copilot" && <CopilotPage />}
          {page === "sandbox" && <SandboxPage />}
          {page === "credentials" && <CredentialsPage />}
        </div>
      </div>
    </Dialog>
  );
}
