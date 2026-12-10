import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { api, type ActuatorEndpoint, type ActuatorReply, type BuildTask } from "../../lib/ipc";
import { useStore } from "../../lib/store";
import { Button, Check, Empty, Icon, IconButton, SearchField, cx } from "../../ui";
import { useT } from "../../lib/i18n";
import { ToolWindow } from "../../workbench/ToolWindow";
import { isSpringRun, runTask, useBuildProjects } from "../run/buildState";
import { debugTask } from "../debug/debugState";
import { classesOf, openClass, ownPackages, shortType } from "./springModel";
import { CodeBeansPane, CodeBody, CodeMappingsPane, useSpringIndex } from "./SpringCode";

type Tab = "beans" | "mappings" | "health" | "env";

// Actuator JSON (Spring Boot 2.x/3.x).
interface Bean { aliases?: string[]; scope?: string; type?: string; resource?: string | null; dependencies?: string[] }
interface Beans { contexts: Record<string, { beans: Record<string, Bean>; parentId?: string | null }> }
interface HandlerMethod { className: string; name: string; descriptor?: string }
interface Mapping { handler: string; predicate: string; details?: { handlerMethod?: HandlerMethod; requestMappingConditions?: { methods?: string[]; patterns?: string[] } } | null }
interface Mappings { contexts: Record<string, { mappings: { dispatcherServlets?: Record<string, Mapping[]>; dispatcherHandlers?: Record<string, Mapping[]> } }> }
interface Health { status: string; components?: Record<string, Health>; details?: Record<string, unknown> }
interface Env { activeProfiles: string[]; propertySources: { name: string; properties?: Record<string, { value: unknown; origin?: string }> }[] }

/** One read of an endpoint; refetched when `version` changes. */
function useActuator<T>(task: BuildTask | undefined, port: number | undefined, endpoint: ActuatorEndpoint, version: number) {
  const root = useStore((s) => s.project?.root ?? "");
  const [state, setReply] = useState<{ key: string; reply: ActuatorReply<T> | { status: "error"; message: string } } | null>(null);
  const key = `${task?.id}:${port}:${endpoint}`;
  const [loading, setLoading] = useState(false);
  useEffect(() => {
    if (!task || !port) return;
    let alive = true;
    setLoading(true);
    api.springActuator<T>(root, task.project, port, endpoint)
      .then((r) => alive && setReply({ key, reply: r }))
      .catch((e) => alive && setReply({ key, reply: { status: "error", message: String(e?.message ?? e) } }))
      .finally(() => alive && setLoading(false));
    return () => { alive = false; };
  }, [root, task, port, endpoint, version, key]);
  // Only this endpoint's answer (not the previous tab's while the new one loads).
  return { reply: state?.key === key ? state.reply : null, loading };
}

/**
 * Spring tool window: the running Spring Boot app as Actuator sees it – Beans (with their
 * dependencies and where they are injected), request mappings, health and environment.
 */
export default function SpringView() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const builds = useStore((s) => s.builds);
  const { projects } = useBuildProjects();
  const apps = useMemo(() => projects.flatMap((p) => p.tasks.filter(isSpringRun)), [projects]);
  const [appId, setAppId] = useState<string | null>(null);
  const app = apps.find((a) => a.id === appId) ?? apps[0];
  const run = builds.find((b) => b.root === root && b.task.id === app?.id && b.state.state === "running");
  const port = run?.port ?? app?.port ?? undefined;
  const [tab, setTab] = useState<Tab>("beans");
  const [version, setVersion] = useState(0);
  const refresh = useCallback(() => setVersion((v) => v + 1), []);
  // Re-read once the app is up (health turns 2xx) or stops.
  useEffect(refresh, [run?.health, !!run, refresh]);

  const endpoint: ActuatorEndpoint = tab;
  const health = useActuator<Health>(app, port, "health", version).reply;
  const status = health?.status === "ok" ? health.data.status : undefined;
  // Beans and endpoints: from the running app (Actuator) or from the code (Spring Tools).
  const [picked, setSource] = useState<"app" | "code" | null>(null);
  const source = tab === "health" || tab === "env" ? "app" : picked ?? (status ? "app" : "code");
  const { reply, loading } = useActuator<unknown>(source === "app" ? app : undefined, port, endpoint, version);
  const index = useSpringIndex(source === "code", version);

  if (!app) {
    return (
      <ToolWindow id="spring" title={t("Spring")}>
        <Empty title={t("No Spring Boot application")}>
          <span className="subtle">{t("Projects that use spring-boot-maven-plugin or the Spring Boot Gradle plugin appear here.")}</span>
        </Empty>
      </ToolWindow>
    );
  }

  const tabs = [
    { id: "beans" as const, label: t("Beans"), icon: "bean" as const },
    { id: "mappings" as const, label: t("Endpoints"), icon: "web" as const },
    { id: "health" as const, label: t("Health"), icon: "success" as const },
    { id: "env" as const, label: t("Environment"), icon: "node-property" as const },
  ];

  return (
    <ToolWindow id="spring" title={t("Spring")} tabs={{ items: tabs, value: tab, onChange: setTab }}>
      <div className="toolbar" role="toolbar" aria-label={t("Spring actions")}>
        {apps.length > 1 ? (
          <select className="select small" value={app.id} onChange={(e) => setAppId(e.target.value)} aria-label={t("Application")}>
            {apps.map((a) => <option key={a.id} value={a.id}>{a.project || a.title}</option>)}
          </select>
        ) : (
          <span className="small ellipsis" style={{ fontWeight: 600, padding: "0 6px" }}>{app.project || projects.find((p) => p.path === app.project)?.name}</span>
        )}
        <span className="subtle small mono">:{port}</span>
        {status && <span className={cx("chip", status === "UP" ? "success" : "warning")}>{status}</span>}
        <span className="grow" />
        {(tab === "beans" || tab === "mappings") && (
          <span className="segmented" role="group" aria-label={t("Source")}>
            <button className={cx("btn small", source === "code" && "pressed")} aria-pressed={source === "code"} onClick={() => setSource("code")} title={t("From the source code (Spring Tools)")}>{t("Code")}</button>
            <button className={cx("btn small", source === "app" && "pressed")} aria-pressed={source === "app"} onClick={() => setSource("app")} title={t("From the running app (Actuator)")}>{t("Running App")}</button>
          </span>
        )}
        {!run && !status && <IconButton icon="run-play" size="small" tone="success" title={t("Start Spring Boot")} onClick={() => runTask(app)} />}
        {!run && !status && app.debuggable && <IconButton icon="debug" size="small" tone="success" title={t("Debug")} onClick={() => debugTask(app)} />}
        <IconButton icon="refresh" size="small" title={t("Refresh")} disabled={loading} onClick={refresh} />
      </div>
      {source === "code" ? (
        <CodeBody state={index.state} reload={index.reload}>
          {(beans) => (tab === "beans" ? <CodeBeansPane beans={beans} /> : <CodeMappingsPane beans={beans} />)}
        </CodeBody>
      ) : <Body reply={reply} running={!!run} app={app}>
        {(data) =>
          tab === "beans" ? <BeansPane data={data as Beans} /> :
          tab === "mappings" ? <MappingsPane data={data as Mappings} /> :
          tab === "health" ? <HealthPane data={data as Health} /> :
          <EnvPane data={data as Env} />}
      </Body>}
    </ToolWindow>
  );
}

function Body({ reply, running, app, children }: {
  reply: ActuatorReply<unknown> | { status: "error"; message: string } | null; running: boolean; app: BuildTask; children: (data: unknown) => ReactNode;
}) {
  const t = useT();
  if (!reply) return <Empty title={t("Connecting…")} />;
  if (reply.status === "ok") return <>{children(reply.data)}</>;
  if (reply.status === "error") return <Empty title={t("Can't read the application")}><span className="subtle">{reply.message}</span></Empty>;
  if (reply.status === "notRunning") {
    return (
      <Empty title={running ? t("The application is starting…") : t("The application isn't running")}>
        <span className="subtle">{t("Beans, endpoints and health come from the running app (Spring Boot Actuator).")}</span>
        {!running && (
          <div className="row" style={{ gap: 8, marginTop: 8 }}>
            <Button variant="primary" icon="run-play" onClick={() => runTask(app)}>{t("Start Spring Boot")}</Button>
            {app.debuggable && <Button icon="debug" onClick={() => debugTask(app)}>{t("Debug")}</Button>}
          </div>
        )}
      </Empty>
    );
  }
  if (!reply.actuator) {
    const snippet = app.tool === "Gradle"
      ? `implementation("org.springframework.boot:spring-boot-starter-actuator")`
      : `<dependency>\n  <groupId>org.springframework.boot</groupId>\n  <artifactId>spring-boot-starter-actuator</artifactId>\n</dependency>`;
    return (
      <Empty title={t("Spring Boot Actuator is missing")}>
        <span className="subtle">{t("Add this dependency and restart the app to see its beans, endpoints and health:")}</span>
        <pre className="spring-snippet mono small">{snippet}</pre>
        <Button small icon="copy" onClick={() => navigator.clipboard.writeText(snippet)}>{t("Copy")}</Button>
      </Empty>
    );
  }
  return (
    <Empty title={`${t("Endpoint not available")} (HTTP ${reply.code})`}>
      <span className="subtle">
        {t("Restart the app from HearthIDEA – it then exposes beans, mappings, health and env on localhost. Or add them to management.endpoints.web.exposure.include.")}
      </span>
      <span className="subtle mono small">{reply.url}</span>
    </Empty>
  );
}

function BeansPane({ data }: { data: Beans }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [q, setQ] = useState("");
  const [own, setOwn] = useState(true);
  const [open, setOpen] = useState<Set<string>>(new Set());
  const [sel, setSel] = useState<string | null>(null);
  const beans = useMemo(() => Object.values(data.contexts ?? {}).flatMap((c) => Object.entries(c.beans ?? {}).map(([name, b]) => ({ name, ...b }))), [data]);
  const byName = useMemo(() => new Map(beans.map((b) => [b.name, b])), [beans]);
  const usedBy = useMemo(() => {
    const m = new Map<string, string[]>();
    for (const b of beans) for (const d of b.dependencies ?? []) m.set(d, [...(m.get(d) ?? []), b.name]);
    return m;
  }, [beans]);
  const mine = useMemo(() => ownPackages(beans, root), [beans, root]);
  const ownClass = (b: Bean) => classesOf(b.type, b.resource).find((c) => mine.some((p) => c.startsWith(`${p}.`)));
  const isOwn = (b: Bean) => !!ownClass(b);
  const needle = q.trim().toLowerCase();
  const shown = beans
    .filter((b) => (!own || isOwn(b)) && (!needle || b.name.toLowerCase().includes(needle) || (b.type ?? "").toLowerCase().includes(needle)))
    .sort((a, b) => a.name.localeCompare(b.name));
  const toggle = (k: string) => setOpen((o) => { const n = new Set(o); n.has(k) ? n.delete(k) : n.add(k); return n; });
  const go = (b: Bean) => { const c = ownClass(b) ?? classesOf(b.type, b.resource)[0]; if (c) openClass(root, c); };
  const reveal = (name: string) => { setQ(""); if (!isOwn(byName.get(name) ?? {})) setOwn(false); setSel(name); setTimeout(() => document.getElementById(`bean-${name}`)?.scrollIntoView({ block: "nearest" }), 0); };

  return (
    <div className="col fill">
      <div className="spring-filter">
        <SearchField value={q} onChange={setQ} placeholder={t("Filter beans by name or type")} />
        <Check on={own} onChange={setOwn} label={t("Project beans only")} />
        <span className="subtle small">{shown.length} / {beans.length}</span>
      </div>
      <div className="tree fill" role="tree" aria-label={t("Beans")} tabIndex={0} style={{ overflowX: "hidden" }}>
        {shown.map((b) => {
          const isOpen = open.has(b.name);
          const deps = b.dependencies ?? [];
          const users = usedBy.get(b.name) ?? [];
          return (
            <div key={b.name} role="group">
              <div id={`bean-${b.name}`} role="treeitem" aria-expanded={isOpen} aria-selected={sel === b.name}
                className={cx("tree-row", sel === b.name && "selected")} title={b.type}
                onClick={() => { setSel(b.name); toggle(b.name); }} onDoubleClick={() => go(b)}>
                <Icon name={isOpen ? "chevron-down" : "chevron-right"} size={14} />
                <Icon name="bean" />
                <span className="label" style={{ minWidth: "4em" }}>{b.name}</span>
                <span className="detail small">{shortType(classesOf(b.type, b.resource)[0] ?? b.type ?? "")}</span>
                {b.scope && b.scope !== "singleton" && <span className="chip small">{b.scope}</span>}
                <span className="row-actions">
                  <IconButton icon="edit-source" size="small" title={t("Go to Class")} onClick={(e) => { e.stopPropagation(); go(b); }} />
                </span>
              </div>
              {isOpen && (
                <div className="spring-bean-detail">
                  <Detail label={t("Class")}><span className="mono small">{b.type}</span></Detail>
                  {b.resource && <Detail label={t("Defined in")}><span className="mono small subtle">{b.resource}</span></Detail>}
                  {!!b.aliases?.length && <Detail label={t("Aliases")}><span className="mono small">{b.aliases.join(", ")}</span></Detail>}
                  <Detail label={`${t("Depends on")} (${deps.length})`}>
                    {deps.length ? deps.map((d) => <BeanLink key={d} name={d} known={byName.has(d)} onClick={() => reveal(d)} />) : <span className="subtle small">–</span>}
                  </Detail>
                  <Detail label={`${t("Injected into")} (${users.length})`}>
                    {users.length ? users.map((d) => <BeanLink key={d} name={d} known onClick={() => reveal(d)} />) : <span className="subtle small">–</span>}
                  </Detail>
                </div>
              )}
            </div>
          );
        })}
        {!shown.length && <Empty title={own && !needle ? t("No beans from this project") : t("No matching beans")} />}
      </div>
    </div>
  );
}

const Detail = ({ label, children }: { label: string; children: ReactNode }) => (
  <div className="spring-detail"><span className="subtle small">{label}</span><span className="spring-detail-value">{children}</span></div>
);
const BeanLink = ({ name, known, onClick }: { name: string; known: boolean; onClick: () => void }) =>
  known ? <button className="chip button mono small" onClick={onClick}>{name}</button> : <span className="chip mono small subtle">{name}</span>;

function MappingsPane({ data }: { data: Mappings }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [q, setQ] = useState("");
  const [own, setOwn] = useState(true);
  const [sel, setSel] = useState<number | null>(null);
  const rows = useMemo(() => {
    const out: { methods: string[]; patterns: string[]; handler: string; method?: HandlerMethod }[] = [];
    for (const c of Object.values(data.contexts ?? {})) {
      const groups = { ...(c.mappings?.dispatcherServlets ?? {}), ...(c.mappings?.dispatcherHandlers ?? {}) };
      for (const list of Object.values(groups)) {
        for (const m of list) {
          const cond = m.details?.requestMappingConditions;
          if (!cond?.patterns?.length) continue; // static resources, welcome page …
          out.push({ methods: cond.methods ?? [], patterns: cond.patterns, handler: m.handler, method: m.details?.handlerMethod });
        }
      }
    }
    return out.sort((a, b) => a.patterns[0].localeCompare(b.patterns[0]) || (a.methods[0] ?? "").localeCompare(b.methods[0] ?? ""));
  }, [data]);
  const needle = q.trim().toLowerCase();
  const shown = rows.filter((r) => (!own || !r.method?.className.startsWith("org.springframework.")) &&
    (!needle || r.patterns.some((p) => p.toLowerCase().includes(needle)) || r.handler.toLowerCase().includes(needle) || r.methods.some((m) => m.toLowerCase() === needle)));
  const go = (r: (typeof rows)[number]) => r.method && openClass(root, r.method.className, r.method.name);

  return (
    <div className="col fill">
      <div className="spring-filter">
        <SearchField value={q} onChange={setQ} placeholder={t("Filter by path, method or controller")} />
        <Check on={own} onChange={setOwn} label={t("Hide Spring's own")} />
        <span className="subtle small">{shown.length} / {rows.length}</span>
      </div>
      <div className="tree fill" role="list" aria-label={t("Endpoints")} style={{ overflowX: "hidden" }}>
        {shown.map((r, i) => (
          <div key={i} role="listitem" className={cx("tree-row", sel === i && "selected")} onClick={() => setSel(i)} onDoubleClick={() => go(r)} title={r.handler}>
            <span className="spring-methods">
              {(r.methods.length ? r.methods : ["ANY"]).map((m) => <span key={m} className={cx("http-method", m.toLowerCase())}>{m}</span>)}
            </span>
            <span className="label mono" style={{ minWidth: "4em" }}>{r.patterns.join(" | ")}</span>
            {r.method && <span className="detail small">{shortType(r.method.className)}#{r.method.name}</span>}
            {r.method && (
              <span className="row-actions">
                <IconButton icon="edit-source" size="small" title={t("Go to Handler")} onClick={(e) => { e.stopPropagation(); go(r); }} />
              </span>
            )}
          </div>
        ))}
        {!shown.length && <Empty title={t("No matching endpoints")} />}
      </div>
    </div>
  );
}

function HealthPane({ data }: { data: Health }) {
  const t = useT();
  const row = (name: string, h: Health, depth: number): ReactNode[] => [
    <div key={`${depth}:${name}`} className="tree-row" style={{ paddingLeft: 8 + depth * 18 }}>
      <Icon name={h.status === "UP" ? "success" : h.status === "UNKNOWN" ? "info" : "error"} />
      <span className="label" style={{ flex: "none" }}>{name}</span>
      <span className={cx("chip small", h.status === "UP" ? "success" : "warning")}>{h.status}</span>
      {h.details && <span className="detail mono small">{Object.entries(h.details).map(([k, v]) => `${k}: ${typeof v === "object" ? JSON.stringify(v) : String(v)}`).join("  ·  ")}</span>}
    </div>,
    ...Object.entries(h.components ?? {}).flatMap(([n, c]) => row(n, c, depth + 1)),
  ];
  return (
    <div className="tree fill" role="list" aria-label={t("Health")} style={{ overflowX: "hidden" }}>
      {row(t("Application"), data, 0)}
      {!data.components && <div className="subtle small" style={{ padding: "8px 12px" }}>{t("Details are hidden. Set management.endpoint.health.show-details=always to see each component.")}</div>}
    </div>
  );
}

function EnvPane({ data }: { data: Env }) {
  const t = useT();
  const [q, setQ] = useState("");
  const [open, setOpen] = useState<Set<string>>(new Set());
  const needle = q.trim().toLowerCase();
  const sources = (data.propertySources ?? [])
    .map((s) => ({ name: s.name, props: Object.entries(s.properties ?? {}).filter(([k, v]) => !needle || k.toLowerCase().includes(needle) || String(v.value).toLowerCase().includes(needle)) }))
    .filter((s) => s.props.length);
  const masked = (data.propertySources ?? []).some((s) => Object.values(s.properties ?? {}).some((p) => p.value === "******"));
  const isOpen = (n: string) => !!needle || open.has(n) || /application.*\.(properties|ya?ml)/.test(n);
  return (
    <div className="col fill">
      <div className="spring-filter">
        <SearchField value={q} onChange={setQ} placeholder={t("Filter properties")} />
        <span className="small subtle">{t("Profiles")}:</span>
        {data.activeProfiles?.length ? data.activeProfiles.map((p) => <span key={p} className="chip small success">{p}</span>) : <span className="chip small">default</span>}
      </div>
      {masked && <div className="subtle small" style={{ padding: "4px 12px" }}>{t("Values are masked by Spring Boot. Set management.endpoint.env.show-values=ALWAYS to see them.")}</div>}
      <div className="tree fill" role="tree" aria-label={t("Environment")} style={{ overflowX: "hidden" }}>
        {sources.map((s) => (
          <div key={s.name} role="group">
            <div className="tree-row" role="treeitem" aria-expanded={isOpen(s.name)} title={s.name}
              onClick={() => setOpen((o) => { const n = new Set(o); n.has(s.name) ? n.delete(s.name) : n.add(s.name); return n; })}>
              <Icon name={isOpen(s.name) ? "chevron-down" : "chevron-right"} size={14} />
              <Icon name="folder" />
              <span className="label" style={{ minWidth: "4em" }}>{s.name}</span>
              <span className="count small">{s.props.length}</span>
            </div>
            {isOpen(s.name) && s.props.map(([k, v]) => (
              <div key={k} className="tree-row" style={{ paddingLeft: 30 }} title={v.origin ?? undefined}>
                <Icon name="node-property" />
                <span className="label mono small" style={{ flex: "none", maxWidth: "50%" }}>{k}</span>
                <span className="mono small">=</span>
                <span className="detail mono small">{typeof v.value === "object" ? JSON.stringify(v.value) : String(v.value)}</span>
              </div>
            ))}
          </div>
        ))}
        {!sources.length && <Empty title={t("No matching properties")} />}
      </div>
    </div>
  );
}
