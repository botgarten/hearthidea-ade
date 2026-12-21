import { useEffect, useMemo, useState, type ReactNode } from "react";
import { api, type LspLocation, type SpringIndexBean, type SpringProjectIndex } from "../../lib/ipc";
import { useStore } from "../../lib/store";
import { notify, openFile } from "../../lib/actions";
import { Button, Empty, Icon, IconButton, SearchField, cx } from "../../ui";
import { useT, t as tr } from "../../lib/i18n";
import { shortType } from "./springModel";

/** `file:///…/root/src/A.java` → `src/A.java` (absolute when outside the project). */
export function uriPath(root: string, uri: string): string {
  let p = decodeURIComponent(uri.replace(/^file:\/\//, ""));
  // Windows: `file:///C:/x` → `C:/x`; drive letters and folders compare case-insensitively.
  const windows = /^\/[A-Za-z]:\//.test(p);
  if (windows) p = p.slice(1);
  const base = root.endsWith("/") ? root : `${root}/`;
  if (windows ? p.toLowerCase().startsWith(base.toLowerCase()) : p.startsWith(base)) p = p.slice(base.length);
  return p;
}

const go = (root: string, loc: LspLocation | undefined, line?: number) => {
  if (!loc?.uri.startsWith("file:")) return;
  openFile(uriPath(root, loc.uri), (line ?? loc.range.start.line) + 1);
};

type State = { kind: "loading" } | { kind: "missing"; message: string } | { kind: "error"; message: string } | { kind: "ok"; projects: SpringProjectIndex[] };

/** Spring Tools' index of the source, re-read while projects are still being indexed. */
export function useSpringIndex(enabled: boolean, version: number): { state: State; reload: () => void } {
  const root = useStore((s) => s.project?.root ?? "");
  const [state, setState] = useState<State>({ kind: "loading" });
  const [tick, setTick] = useState(0);
  useEffect(() => {
    if (!root || !enabled) return;
    let alive = true;
    let timer: number | undefined;
    api.springIndex(root).then(
      (projects) => {
        if (!alive) return;
        setState({ kind: "ok", projects });
        // jdtls imports first, then Spring Tools indexes: poll until every project is in.
        if (!projects.length || projects.some((p) => !p.indexed)) timer = window.setTimeout(() => setTick((n) => n + 1), 3000);
      },
      (e) => {
        if (!alive) return;
        const message = String(e?.message ?? e);
        setState({ kind: /not installed|nicht installiert/i.test(message) || e?.kind === "NotFound" ? "missing" : "error", message });
      },
    );
    return () => { alive = false; window.clearTimeout(timer); };
  }, [root, enabled, version, tick]);
  return { state, reload: () => setTick((n) => n + 1) };
}

/** Wraps the code views: install prompt, start-up and indexing states. */
export function CodeBody({ state, reload, children }: { state: State; reload: () => void; children: (beans: SpringIndexBean[]) => ReactNode }) {
  const t = useT();
  const [busy, setBusy] = useState(false);
  if (state.kind === "loading") return <Empty title={t("Starting Spring Tools…")}><span className="subtle">{t("The first start imports the project into the Java language server and can take a minute.")}</span></Empty>;
  if (state.kind === "missing") {
    const install = async () => {
      setBusy(true);
      try {
        await api.lspInstall("spring");
        notify("success", t("Spring Tools installed"), t("The Java language server restarts to load its extensions."));
        reload();
      } catch (e) {
        notify("error", t("Can't install Spring Tools"), String((e as Error)?.message ?? e));
      } finally {
        setBusy(false);
      }
    };
    return (
      <Empty title={t("Beans and endpoints from the code need Spring Tools")}>
        <span className="subtle">{t("Spring Tools (VMware, open source, EPL) indexes beans, injection points and request mappings without running the app, and completes application.properties and .yml.")}</span>
        <span className="subtle small">{t("Download about 81 MB from Open VSX. Needs Java 25 and the Java language server.")}</span>
        <Button variant="primary" icon="download" disabled={busy} onClick={install}>{busy ? t("Installing…") : t("Install Spring Tools")}</Button>
      </Empty>
    );
  }
  if (state.kind === "error") {
    return (
      <Empty title={t("Spring Tools isn't available")}>
        <span className="subtle">{state.message}</span>
        <Button icon="refresh" onClick={reload}>{t("Try Again")}</Button>
      </Empty>
    );
  }
  const beans = state.projects.flatMap((p) => p.beans ?? []);
  const indexing = !state.projects.length || state.projects.some((p) => !p.indexed);
  if (!beans.length) {
    return <Empty title={indexing ? t("Spring Tools is indexing the project…") : t("No beans in the code")} />;
  }
  return <>{children(beans)}{indexing && <div className="subtle small" style={{ padding: "4px 12px" }}>{t("Still indexing – more may appear.")}</div>}</>;
}

const annotationLabel = (b: SpringIndexBean) => {
  const a = b.annotations?.find((x) => !x.isMetaAnnotation);
  return a ? `@${shortType(a.annotationType)}` : b.isConfiguration ? "@Configuration" : undefined;
};
const provides = (b: SpringIndexBean, type: string) => b.type === type || !!b.supertypes?.includes(type);

/** Beans as Spring Tools found them in the source: annotation, injection points, users. */
export function CodeBeansPane({ beans }: { beans: SpringIndexBean[] }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [q, setQ] = useState("");
  const [open, setOpen] = useState<Set<string>>(new Set());
  const [sel, setSel] = useState<string | null>(null);
  const needle = q.trim().toLowerCase();
  const sorted = useMemo(() => [...beans].sort((a, b) => a.name.localeCompare(b.name)), [beans]);
  const shown = sorted.filter((b) => !needle || b.name.toLowerCase().includes(needle) || b.type.toLowerCase().includes(needle) || (annotationLabel(b) ?? "").toLowerCase().includes(needle));
  const key = (b: SpringIndexBean) => `${b.name}@${b.location?.uri}`;
  const reveal = (b: SpringIndexBean) => { setQ(""); setSel(key(b)); setOpen((o) => new Set(o).add(key(b))); setTimeout(() => document.getElementById(`cbean-${key(b)}`)?.scrollIntoView({ block: "nearest" }), 0); };

  return (
    <div className="col fill">
      <div className="spring-filter">
        <SearchField value={q} onChange={setQ} placeholder={t("Filter beans by name, type or annotation")} />
        <span className="subtle small">{shown.length} / {beans.length}</span>
      </div>
      <div className="tree fill" role="tree" aria-label={t("Beans")} tabIndex={0} style={{ overflowX: "hidden" }}>
        {shown.map((b) => {
          const k = key(b);
          const isOpen = open.has(k);
          const ips = b.injectionPoints ?? [];
          const users = beans.filter((o) => o !== b && (o.injectionPoints ?? []).some((ip) => provides(b, ip.type)));
          const label = annotationLabel(b);
          return (
            <div key={k} role="group">
              <div id={`cbean-${k}`} role="treeitem" aria-expanded={isOpen} aria-selected={sel === k} className={cx("tree-row", sel === k && "selected")} title={b.type}
                onClick={() => { setSel(k); setOpen((o) => { const n = new Set(o); n.has(k) ? n.delete(k) : n.add(k); return n; }); }}
                onDoubleClick={() => go(root, b.location)}>
                <Icon name={isOpen ? "chevron-down" : "chevron-right"} size={14} />
                <Icon name={b.isConfiguration ? "spring" : "bean"} />
                <span className="label" style={{ minWidth: "4em" }}>{b.name}</span>
                <span className="detail small">{shortType(b.type)}</span>
                {label && <span className="chip small">{label}</span>}
                <span className="row-actions">
                  <IconButton icon="edit-source" size="small" title={t("Go to Declaration")} onClick={(e) => { e.stopPropagation(); go(root, b.location); }} />
                </span>
              </div>
              {isOpen && (
                <div className="spring-bean-detail">
                  <div className="spring-detail"><span className="subtle small">{t("Class")}</span><span className="spring-detail-value"><span className="mono small">{b.type}</span></span></div>
                  <div className="spring-detail">
                    <span className="subtle small">{`${t("Injection points")} (${ips.length})`}</span>
                    <span className="spring-detail-value" style={{ flexDirection: "column", alignItems: "flex-start" }}>
                      {ips.length ? ips.map((ip, i) => {
                        const match = beans.filter((o) => provides(o, ip.type));
                        return (
                          <span key={i} className="row" style={{ gap: 6, flexWrap: "wrap" }}>
                            <button className="chip button mono small" title={t("Go to Injection Point")} onClick={() => go(root, ip.location)}>{ip.name}: {shortType(ip.type)}</button>
                            <span className="subtle small">→</span>
                            {match.length ? match.map((m) => <button key={key(m)} className="chip button mono small" onClick={() => reveal(m)}>{m.name}</button>)
                              : <span className="chip mono small subtle" title={t("Provided by a library or auto-configuration")}>{t("external")}</span>}
                          </span>
                        );
                      }) : <span className="subtle small">–</span>}
                    </span>
                  </div>
                  <div className="spring-detail">
                    <span className="subtle small">{`${t("Injected into")} (${users.length})`}</span>
                    <span className="spring-detail-value">{users.length ? users.map((u) => <button key={key(u)} className="chip button mono small" onClick={() => reveal(u)}>{u.name}</button>) : <span className="subtle small">–</span>}</span>
                  </div>
                </div>
              )}
            </div>
          );
        })}
        {!shown.length && <Empty title={tr("No matching beans")} />}
      </div>
    </div>
  );
}

interface CodeMapping { methods: string[]; path: string; bean: SpringIndexBean; line?: number; signature?: string }

/** Request mappings Spring Tools found in controllers (children of their beans). */
export function codeMappings(beans: SpringIndexBean[]): CodeMapping[] {
  const out: CodeMapping[] = [];
  const walk = (bean: SpringIndexBean, el: { children?: SpringIndexBean["children"] }) => {
    for (const c of el.children ?? []) {
      if (typeof c.path === "string" && Array.isArray(c.httpMethods)) {
        out.push({ methods: c.httpMethods, path: c.path, bean, line: c.range?.start.line, signature: c.methodSignature });
      }
      walk(bean, c);
    }
  };
  for (const b of beans) walk(b, b);
  return out.sort((a, b) => a.path.localeCompare(b.path) || (a.methods[0] ?? "").localeCompare(b.methods[0] ?? ""));
}

export function CodeMappingsPane({ beans }: { beans: SpringIndexBean[] }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [q, setQ] = useState("");
  const [sel, setSel] = useState<number | null>(null);
  const rows = useMemo(() => codeMappings(beans), [beans]);
  const needle = q.trim().toLowerCase();
  const shown = rows.filter((r) => !needle || r.path.toLowerCase().includes(needle) || r.bean.type.toLowerCase().includes(needle) || r.methods.some((m) => m.toLowerCase() === needle));
  return (
    <div className="col fill">
      <div className="spring-filter">
        <SearchField value={q} onChange={setQ} placeholder={t("Filter by path, method or controller")} />
        <span className="subtle small">{shown.length} / {rows.length}</span>
      </div>
      <div className="tree fill" role="list" aria-label={t("Endpoints")} style={{ overflowX: "hidden" }}>
        {shown.map((r, i) => (
          <div key={i} role="listitem" className={cx("tree-row", sel === i && "selected")} onClick={() => setSel(i)} onDoubleClick={() => go(root, r.bean.location, r.line)} title={r.signature ?? r.bean.type}>
            <span className="spring-methods">
              {(r.methods.length ? r.methods : ["ANY"]).map((m) => <span key={m} className={cx("http-method", m.toLowerCase())}>{m}</span>)}
            </span>
            <span className="label mono" style={{ minWidth: "4em" }}>{r.path}</span>
            <span className="detail small">{shortType(r.bean.type)}</span>
            <span className="row-actions">
              <IconButton icon="edit-source" size="small" title={t("Go to Handler")} onClick={(e) => { e.stopPropagation(); go(root, r.bean.location, r.line); }} />
            </span>
          </div>
        ))}
        {!shown.length && <Empty title={rows.length ? t("No matching endpoints") : t("No request mappings in the code")} />}
      </div>
    </div>
  );
}
