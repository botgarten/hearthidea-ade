import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type Branch, type CIRemoteInfo, type Commit, type CRSummary } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { openCommitDiff, openTab } from "../../lib/actions";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton, SearchField, Split, cx, useMenu, type IconName } from "../../ui";
import { DiffLines } from "./DiffView";
import { checkout, fetch, gitConsole, gitOp, push, update } from "./gitActions";
import { useT } from "../../lib/i18n";
import { confirmDialog } from "../../lib/prompt";

type Tab = "log" | "branches" | "stashes" | "requests" | "console";

function RefLabels({ refs }: { refs: string }) {
  if (!refs) return null;
  return (
    <>
      {refs.split(",").map((r) => r.trim()).filter(Boolean).map((r) => {
        const head = r.startsWith("HEAD");
        const name = r.replace(/^HEAD -> /, "").replace(/^tag: /, "");
        return (
          <span key={r} className={cx("ref-label", head && "head", name.includes("/") && !head && "remote")} title={r}>
            <Icon name={r.startsWith("tag:") ? "tag" : "branch-label"} size={12} />
            {name}
          </span>
        );
      })}
    </>
  );
}

function shortDate(iso: string) {
  const d = new Date(iso);
  if (isNaN(+d)) return iso;
  const today = new Date();
  if (d.toDateString() === today.toDateString()) return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  return d.toLocaleDateString([], { day: "2-digit", month: "2-digit", year: "2-digit" }) + " " + d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

function LogTab() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const git = useStore((s) => s.git);
  const [ref, setRef] = useState<string>("");
  const [branches, setBranches] = useState<Branch[]>([]);
  const [commits, setCommits] = useState<Commit[]>([]);
  const [q, setQ] = useState("");
  const [sel, setSel] = useState<string | null>(null);
  const [show, setShow] = useState<string>("");
  const menu = useMenu();
  useEffect(() => {
    api.gitBranches(root).then(setBranches).catch(() => {});
  }, [root, git?.branch]);
  useEffect(() => {
    api.gitLog(root, ref || undefined, 500).then(setCommits).catch(() => setCommits([]));
  }, [root, ref, git?.recentCommits[0], git?.ahead, git?.behind]);
  useEffect(() => {
    if (!sel) return setShow("");
    api.gitShow(root, sel).then(setShow).catch(() => setShow(""));
  }, [root, sel]);
  const filtered = useMemo(() => {
    const l = q.toLowerCase();
    return l ? commits.filter((c) => `${c.subject} ${c.author} ${c.hash}`.toLowerCase().includes(l)) : commits;
  }, [commits, q]);
  const selected = commits.find((c) => c.hash === sel);
  const files = useMemo(() => [...show.matchAll(/^diff --git a\/(.+?) b\//gm)].map((m) => m[1]), [show]);

  const pickBranch = (e: React.MouseEvent) =>
    menu(e, [
      { label: t("All"), run: () => setRef("") },
      { separator: true },
      ...branches.filter((b) => !b.name.endsWith("/HEAD")).slice(0, 40).map((b) => ({ label: b.name, icon: (b.isCurrent ? "current-branch" : "local-branch") as IconName, run: () => setRef(b.name) })),
    ]);
  return (
    <Split dir="h" initial={640} min={320} storageKey="gitlog">
      <div className="col fill">
        <div className="toolbar">
          <SearchField value={q} onChange={setQ} placeholder={t("Text or hash")} />
          <button className="chip button" onClick={pickBranch}>
            {t("Branch")}: {ref || t("All")} <Icon name="chevron-down" size={12} />
          </button>
          <span className="grow" />
          <IconButton icon="fetch" title={t("Fetch")} onClick={fetch} />
          <IconButton icon="update" title={t("Update Project…")} shortcut="⌘T" onClick={update} />
          <IconButton icon="push" title={t("Push…")} shortcut="⇧⌘K" onClick={push} />
        </div>
        <div className="fill" style={{ overflow: "auto" }}>
          <table className="table">
            <thead>
              <tr><th style={{ width: "62%" }}>{t("Subject")}</th><th>{t("Author")}</th><th>{t("Date")}</th></tr>
            </thead>
            <tbody>
              {filtered.map((c) => (
                <tr
                  key={c.hash}
                  className={cx(sel === c.hash && "sel")}
                  onClick={() => setSel(c.hash)}
                  onDoubleClick={() => openCommitDiff(c.hash, `${c.hash.slice(0, 8)} ${c.subject}`, show)}
                  onContextMenu={(e) => {
                    setSel(c.hash);
                    menu(e, [
                      { label: t("Copy Revision Number"), icon: "copy", run: () => navigator.clipboard.writeText(c.hash) },
                      { label: t("Show Diff"), icon: "diff", run: () => api.gitShow(root, c.hash).then((d) => openCommitDiff(c.hash, `${c.hash.slice(0, 8)} ${c.subject}`, d)) },
                      { label: t("Checkout Revision"), icon: "local-branch", run: () => checkout(c.hash) },
                    ]);
                  }}
                >
                  <td className="ellipsis" style={{ maxWidth: 0 }}><RefLabels refs={c.refs} />{c.subject}</td>
                  <td className="ellipsis muted" style={{ maxWidth: 140 }}>{c.author}</td>
                  <td className="muted" style={{ whiteSpace: "nowrap" }}>{shortDate(c.date)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {!filtered.length && <Empty title={t("No commits")} />}
        </div>
      </div>
      <div className="col fill">
        {!selected ? (
          <Empty title={t("Select a commit to view changes")} />
        ) : (
          <>
            <div style={{ padding: "8px 12px", borderBottom: "1px solid var(--border)" }} className="selectable">
              <div style={{ fontWeight: 600, marginBottom: 4 }}>{selected.subject}</div>
              <div className="small muted">
                <span className="mono">{selected.hash.slice(0, 10)}</span> · {selected.author} · {shortDate(selected.date)}
              </div>
              <div className="small subtle" style={{ marginTop: 4 }}>{files.length} {t("files")}</div>
            </div>
            <DiffLines diff={show} />
          </>
        )}
      </div>
    </Split>
  );
}

function BranchesTab() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const git = useStore((s) => s.git);
  const [branches, setBranches] = useState<Branch[]>([]);
  const [q, setQ] = useState("");
  const menu = useMenu();
  useEffect(() => {
    api.gitBranches(root).then(setBranches).catch(() => {});
  }, [root, git]);
  const rows = branches.filter((b) => !b.name.endsWith("/HEAD") && (!q || b.name.toLowerCase().includes(q.toLowerCase())));
  const ctx = (e: React.MouseEvent, b: Branch) =>
    menu(e, [
      { label: t("Checkout"), icon: "local-branch", disabled: b.isCurrent, run: () => checkout(b.isRemote ? b.name.replace(/^[^/]+\//, "") : b.name) },
      { label: `${t("Merge into")} ${git?.branch}`, icon: "merge", disabled: b.isCurrent, run: () => gitOp({ op: "merge", branch: b.name }, t("Merged")) },
      { label: t("Show Log"), icon: "history", run: () => set({ dialog: null }) },
    ]);
  return (
    <div className="col fill">
      <div className="toolbar">
        <SearchField value={q} onChange={setQ} placeholder={t("Search branches")} />
        <span className="grow" />
        <IconButton icon="add" title={t("New Branch…")} shortcut="⌥⌘N" onClick={() => set({ dialog: { kind: "newBranch" } })} />
        <IconButton icon="fetch" title={t("Fetch")} onClick={fetch} />
      </div>
      <div className="fill" style={{ overflow: "auto" }}>
        <table className="table">
          <thead><tr><th>{t("Branch")}</th><th>{t("Tracking")}</th><th>{t("Last Commit")}</th><th>{t("Date")}</th></tr></thead>
          <tbody>
            {rows.map((b) => (
              <tr key={b.name} onDoubleClick={() => !b.isCurrent && checkout(b.isRemote ? b.name.replace(/^[^/]+\//, "") : b.name)} onContextMenu={(e) => ctx(e, b)}>
                <td>
                  <span className="row">
                    <Icon name={b.isCurrent ? "current-branch" : b.isRemote ? "branch-label" : "local-branch"} />
                    <span style={{ fontWeight: b.isCurrent ? 600 : 400 }}>{b.name}</span>
                  </span>
                </td>
                <td className="muted">{b.upstream ?? ""} {b.track && <span className="c-accent">{b.track}</span>}</td>
                <td className="ellipsis muted" style={{ maxWidth: 360 }}>{b.subject}</td>
                <td className="muted" style={{ whiteSpace: "nowrap" }}>{b.date ? shortDate(b.date) : ""}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

function StashesTab() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const stashes = useStore((s) => s.git?.stashes ?? []);
  const hasChanges = useStore((s) => (s.git?.changes.length ?? 0) > 0);
  const [sel, setSel] = useState<number | null>(null);
  const [diff, setDiff] = useState("");
  useEffect(() => {
    if (sel === null) return setDiff("");
    api.gitStashDiff(root, sel).then(setDiff).catch(() => setDiff(""));
  }, [root, sel, stashes.length]);
  const current = stashes.find((s) => s.index === sel);
  return (
    <Split dir="h" initial={360} min={220} storageKey="stashes">
      <div className="col fill">
        <div className="toolbar">
          <IconButton icon="shelve" title={t("Stash Changes…")} disabled={!hasChanges} onClick={() => set({ dialog: { kind: "stash" } })} />
          <span className="sep" />
          <IconButton icon="unshelve" title={t("Pop")} disabled={!current} onClick={() => current && gitOp({ op: "stashPop", index: current.index }, t("Stash popped")).then(() => setSel(null))} />
          <IconButton icon="green-check" title={t("Apply")} disabled={!current} onClick={() => current && gitOp({ op: "stashApply", index: current.index }, t("Stash applied"))} />
          <IconButton icon="delete" title={t("Drop")} disabled={!current} onClick={async () => current && (await confirmDialog(t("Drop Stash"), `stash@{${current.index}}: ${current.subject}`, { ok: t("Drop"), danger: true })) && gitOp({ op: "stashDrop", index: current.index }).then(() => setSel(null))} />
        </div>
        <div className="tree fill" role="listbox">
          {!stashes.length && <Empty title={t("No stashes")} />}
          {stashes.map((s) => (
            <div key={s.index} role="option" aria-selected={sel === s.index} className={cx("tree-row", sel === s.index && "selected")} onClick={() => setSel(s.index)}>
              <Icon name="stash" />
              <span className="subtle mono small">{`stash@{${s.index}}`}</span>
              <span className="ellipsis">{s.subject}</span>
            </div>
          ))}
        </div>
      </div>
      <div className="col fill">{current ? <DiffLines diff={diff} /> : <Empty title={t("Select a stash")} />}</div>
    </Split>
  );
}

function RequestsTab() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [remote, setRemote] = useState<CIRemoteInfo | null | undefined>(undefined);
  const [state, setState] = useState<"open" | "merged" | "closed">("open");
  const [list, setList] = useState<CRSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = () => {
    setList(null);
    setError(null);
    api.crList(root, state).then(setList, (e) => setError(String(e.message ?? e)));
  };
  useEffect(() => {
    api.ciRemote(root).then(setRemote, () => setRemote(null));
  }, [root]);
  useEffect(() => {
    if (remote?.hasReadToken) load();
  }, [remote, state]);
  const noun = remote?.provider === "GitLab" ? t("Merge Requests") : t("Pull Requests");
  if (remote === undefined) return <div className="fill" />;
  if (!remote) return <Empty title={t("No GitHub or GitLab remote")}>{t("Add a remote named origin to see pull requests.")}</Empty>;
  if (!remote.hasReadToken)
    return (
      <Empty title={`${t("Connect to")} ${remote.provider}`}>
        <span className="subtle">{t("HearthIDEA needs an access token to read")} {noun}.</span>
        <button className="btn primary" style={{ marginTop: 8 }} onClick={() => set({ dialog: { kind: "ciToken", data: remote } })}>{t("Add Token…")}</button>
      </Empty>
    );
  return (
    <div className="col fill">
      <div className="toolbar">
        {(["open", "merged", "closed"] as const).map((s) => (
          <button key={s} className={cx("chip button", state === s && "selected")} aria-pressed={state === s} onClick={() => setState(s)}>
            {s === "open" ? t("Open") : s === "merged" ? t("Merged") : t("Closed")}
          </button>
        ))}
        <span className="grow" />
        <IconButton icon="add" title={remote.provider === "GitLab" ? t("New Merge Request…") : t("New Pull Request…")} disabled={!remote.hasWriteToken} onClick={() => set({ dialog: { kind: "createCR", data: remote } })} />
        <IconButton icon="refresh" title={t("Refresh")} onClick={load} />
        <IconButton icon="external-link" title={t("Open in Browser")} onClick={() => openUrl(remote.webUrl)} />
      </div>
      {error && <div className="banner error"><Icon name="error" /><span className="grow">{error}</span></div>}
      <div className="tree fill" role="list">
        {list?.length === 0 && <Empty title={`${t("No")} ${noun}`} />}
        {list?.map((cr) => (
          <div
            key={cr.number}
            role="listitem"
            className="tree-row"
            style={{ height: "auto", padding: "6px 12px", alignItems: "flex-start" }}
            onDoubleClick={() => openTab({ id: `cr:${cr.number}`, kind: "cr", number: cr.number, title: `#${cr.number}` })}
          >
            <Icon name={cr.state === "merged" ? "pr-merged" : cr.state === "closed" ? "pr-closed" : "pr-open"} />
            <div className="col grow">
              <span className="ellipsis" style={{ fontWeight: 500 }}>{cr.draft && <span className="chip">Draft</span>}{cr.title}</span>
              <span className="small subtle ellipsis">
                #{cr.number} · {cr.author} · {cr.source} → {cr.target}{cr.updatedAt ? ` · ${shortDate(cr.updatedAt)}` : ""}
              </span>
            </div>
            <IconButton icon="review" size="small" title={t("Review")} onClick={() => openTab({ id: `cr:${cr.number}`, kind: "cr", number: cr.number, title: `#${cr.number}` })} />
          </div>
        ))}
      </div>
    </div>
  );
}

function ConsoleTab() {
  const t = useT();
  const entries = useSyncExternalStore(gitConsole.subscribe, () => gitConsole.entries().length);
  void entries;
  const list = gitConsole.entries();
  return (
    <div className="row fill" style={{ alignItems: "stretch" }}>
      <div className="rail">
        <IconButton icon="delete" size="small" title={t("Clear All")} onClick={gitConsole.clear} />
      </div>
      <pre className="console wrap" role="log">
        {!list.length && <div className="sys">{t("Git commands run by HearthIDEA appear here.")}</div>}
        {list.map((e, i) => (
          <div key={i}>
            <div className="subtle">{new Date(e.time).toLocaleTimeString()}: <span className={e.ok ? undefined : "err"}>{e.command}</span></div>
            {e.output && <div className={e.ok ? undefined : "err"}>{e.output.trimEnd()}</div>}
          </div>
        ))}
      </pre>
    </div>
  );
}

/** Git tool window (⌘9): Log, Branches, Stashes, Pull/Merge Requests and Console as content tabs. */
export default function GitView() {
  const t = useT();
  const provider = useStore((s) => (s.git?.remoteUrl?.includes("gitlab") ? "GitLab" : "GitHub"));
  const [tab, setTab] = useState<Tab>(() => (localStorage.getItem("hearth2:gitTab") as Tab) || "log");
  const change = (x: Tab) => {
    setTab(x);
    localStorage.setItem("hearth2:gitTab", x);
  };
  const items: { id: Tab; label: string }[] = [
    { id: "log", label: t("Log") },
    { id: "branches", label: t("Branches") },
    { id: "stashes", label: t("Stashes") },
    { id: "requests", label: provider === "GitLab" ? t("Merge Requests") : t("Pull Requests") },
    { id: "console", label: t("Console") },
  ];
  return (
    <ToolWindow id="git" title={t("Git")} tabs={{ items, value: tab, onChange: change }}>
      {tab === "log" && <LogTab />}
      {tab === "branches" && <BranchesTab />}
      {tab === "stashes" && <StashesTab />}
      {tab === "requests" && <RequestsTab />}
      {tab === "console" && <ConsoleTab />}
    </ToolWindow>
  );
}
