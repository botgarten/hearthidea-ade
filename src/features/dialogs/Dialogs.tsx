import { Suspense, lazy, useEffect, useRef, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { CheckpointsDialog } from "../agents/checkpoints";
import { branchFor, createWorktree } from "../vcs/worktrees";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type AgentInfo, type AgentKind, type CIRemoteInfo, type HookTrigger, type Issue } from "../../lib/ipc";
import { get, set, useStore } from "../../lib/store";
import { attempt, notify, openProject, startAgent, startsAsChat } from "../../lib/actions";
import type { ConfirmData, InputData } from "../../lib/prompt";
import { Button, Check, Dialog, Icon, agentIcon, cx } from "../../ui";
import { createBranch, gitOp, update } from "../vcs/gitActions";
import { findInFiles } from "../find/findActions";
import { openSpec, reloadSpecs } from "../specs/specState";
import { useT } from "../../lib/i18n";
import { NewContainerDialog } from "../services/NewContainerDialog";

const WhatsNewDialog = lazy(() => import("../whatsnew/WhatsNewDialog"));

const close = () => set({ dialog: null });

function ConfirmDialog({ d }: { d: ConfirmData }) {
  const t = useT();
  const done = (ok: boolean) => { close(); d.resolve(ok); };
  return (
    <Dialog title={d.title} onClose={() => done(false)} width={440}
      footer={<><Button onClick={() => done(false)}>{t("Cancel")}</Button><Button variant={d.danger ? "danger" : "primary"} autoFocus onClick={() => done(true)}>{d.ok ?? t("OK")}</Button></>}>
      {d.message && <div className="selectable" style={{ whiteSpace: "pre-wrap" }}>{d.message}</div>}
    </Dialog>
  );
}

function InputDialog({ d }: { d: InputData }) {
  const t = useT();
  const [v, setV] = useState(d.value ?? "");
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    ref.current?.focus();
    if (d.select) ref.current?.setSelectionRange(d.select[0], d.select[1]);
    else ref.current?.select();
  }, []);
  const done = (x: string | null) => { close(); d.resolve(x); };
  return (
    <Dialog title={d.title} onClose={() => done(null)} width={460}
      footer={<><Button onClick={() => done(null)}>{t("Cancel")}</Button><Button variant="primary" disabled={!v.trim()} onClick={() => done(v)}>{d.ok ?? t("OK")}</Button></>}>
      {d.label && <label className="small muted">{d.label}</label>}
      <input ref={ref} className="field" value={v} onChange={(e) => setV(e.target.value)} onKeyDown={(e) => e.key === "Enter" && v.trim() && done(v)} />
    </Dialog>
  );
}

function StartAgentDialog({ data }: { data?: { kind?: AgentKind; login?: boolean } }) {
  const t = useT();
  const prefs = useStore((s) => s.prefs);
  const project = useStore((s) => s.project);
  const runs = useStore((s) => s.runs.filter((r) => r.directory === s.project?.root && r.sessionId && !r.isRunning));
  const [agents, setAgents] = useState<AgentInfo[]>([]);
  const [kind, setKind] = useState<AgentKind>(data?.kind ?? (prefs.defaultAgent as AgentKind));
  const [model, setModel] = useState("");
  const [effort, setEffort] = useState("");
  const [resume, setResume] = useState("");
  const [login, setLogin] = useState(!!data?.login);
  const [chat, setChat] = useState(startsAsChat(kind));
  const isRepo = useStore((s) => !!s.git?.isRepo);
  const [own, setOwn] = useState(false);
  const [branch, setBranch] = useState(() => branchFor(""));
  const [busy, setBusy] = useState(false);
  const separate = own && isRepo && !login && !resume;
  useEffect(() => setChat(startsAsChat(kind)), [kind]);
  useEffect(() => { api.agentKinds().then(setAgents).catch(() => {}); }, []);
  const info = agents.find((a) => a.kind === kind);
  // GitHub Copilot CLI comes first: we put it in the foreground.
  const ordered = [...agents.filter((a) => a.kind === "copilot"), ...agents.filter((a) => a.kind !== "copilot")];
  const go = async () => {
    let dir = project?.root;
    if (separate && dir) {
      setBusy(true);
      dir = await createWorktree(dir, branch.trim());
      setBusy(false);
      if (!dir) return;
    }
    close();
    await startAgent(kind, { model: model || undefined, effort: effort || undefined }, dir, resume || undefined, login, !!info?.chat && chat);
  };
  return (
    <Dialog title={t("New Agent Session")} onClose={close} width={560}
      footer={<><Button onClick={close}>{t("Cancel")}</Button><Button variant="primary" disabled={!info?.installed || !project || busy || (separate && !branch.trim())} onClick={go}>{login ? t("Log In") : t("Start")}</Button></>}>
      <div className="agent-picker">
        {ordered.map((a) => (
          <button key={a.kind} className={cx("agent-pick", kind === a.kind && "selected", !a.installed && "dim")} onClick={() => { setKind(a.kind); setModel(""); setEffort(""); }} title={a.installed ? a.path ?? "" : a.installHint}>
            <Icon name={agentIcon(a.kind)} size={24} />
            <span>{a.displayName}</span>
          </button>
        ))}
      </div>
      {info && !info.installed && <div className="banner warning"><Icon name="warning" /><span className="grow mono small selectable">{info.installHint}</span></div>}
      <div className="form-grid">
        {info?.chat && !login && (
          <>
            <label>{t("View")}</label>
            <div className="row">
              <div className="seg" role="radiogroup" aria-label={t("View")}>
                <button role="radio" aria-checked={chat} className={cx(chat && "on")} onClick={() => setChat(true)}><Icon name="agent-chat" size={14} />{t("Chat")}</button>
                <button role="radio" aria-checked={!chat} className={cx(!chat && "on")} onClick={() => setChat(false)}><Icon name="terminal" size={14} />{t("Terminal")}</button>
              </div>
              {chat && <span className="chip">{t("Experimental")}</span>}
            </div>
          </>
        )}
        {info && info.modelChoices.length > 0 && (
          <>
            <label>{t("Model")}</label>
            <select className="select" value={model} onChange={(e) => setModel(e.target.value)}>
              <option value="">{t("Default")}</option>
              {info.modelChoices.map((m) => <option key={m} value={m}>{m}</option>)}
            </select>
          </>
        )}
        {info && info.effortChoices.length > 0 && (
          <>
            <label>{t("Effort")}</label>
            <select className="select" value={effort} onChange={(e) => setEffort(e.target.value)}>
              <option value="">{t("Default")}</option>
              {info.effortChoices.map((m) => <option key={m} value={m}>{m}</option>)}
            </select>
          </>
        )}
        {runs.filter((r) => r.kind === kind).length > 0 && (
          <>
            <label>{t("Resume")}</label>
            <select className="select" value={resume} onChange={(e) => setResume(e.target.value)}>
              <option value="">{t("New session")}</option>
              {runs.filter((r) => r.kind === kind).map((r) => <option key={r.id} value={r.sessionId!}>{r.title || r.sessionId}</option>)}
            </select>
          </>
        )}
      </div>
      {isRepo && !login && !resume && (
        <div className="col" style={{ gap: 6 }}>
          <Check on={own} onChange={setOwn} label={t("Work in its own worktree")} />
          {own && <input className="field mono" aria-label={t("Branch")} value={branch} onChange={(e) => setBranch(e.target.value)} />}
          {own && <div className="small subtle">{t("The agent gets a copy of the project in a folder next to it, on its own branch. Uncommitted changes and ignored files (such as node_modules) are not in it.")}</div>}
        </div>
      )}
      {info?.canLogin && <Check on={login} onChange={setLogin} label={t("Log in only (opens the agent's login flow)")} />}
      <div className="small subtle">{project?.root} · {get().prefs && "nono sandbox"}</div>
    </Dialog>
  );
}

function CloneDialog() {
  const t = useT();
  const [url, setUrl] = useState("");
  const [dir, setDir] = useState("");
  const [busy, setBusy] = useState(false);
  const name = url.replace(/\.git$/, "").split(/[/:]/).pop() ?? "";
  const go = async () => {
    setBusy(true);
    const dest = `${dir}/${name}`;
    const ok = await attempt(() => api.gitClone(url.trim(), dest), "Clone failed");
    setBusy(false);
    if (ok !== undefined) { close(); openProject(dest); }
  };
  return (
    <Dialog title={t("Clone Repository")} onClose={close} width={560}
      footer={<><Button onClick={close}>{t("Cancel")}</Button><Button variant="primary" disabled={!url || !dir || busy} onClick={go}>{busy ? t("Cloning…") : t("Clone")}</Button></>}>
      <div className="form-grid">
        <label>URL</label>
        <input className="field" autoFocus value={url} onChange={(e) => setUrl(e.target.value)} placeholder="https://github.com/owner/repo.git" />
        <label>{t("Directory")}</label>
        <div className="row">
          <input className="field grow" value={dir ? `${dir}/${name}` : ""} readOnly placeholder={t("Choose a parent folder")} />
          <Button onClick={async () => { const d = await openDialog({ directory: true }); if (typeof d === "string") setDir(d); }}>{t("Browse…")}</Button>
        </div>
      </div>
    </Dialog>
  );
}

function NewBranchDialog() {
  const t = useT();
  const branch = useStore((s) => s.git?.branch);
  const [name, setName] = useState("");
  const valid = /^[\w./-]+$/.test(name) && !name.includes("..") && !name.endsWith("/") && !name.endsWith(".lock");
  const go = () => { close(); createBranch(name); };
  return (
    <Dialog title={`${t("Create New Branch from")} ${branch ?? "HEAD"}`} onClose={close} width={460}
      footer={<><Button onClick={close}>{t("Cancel")}</Button><Button variant="primary" disabled={!valid} onClick={go}>{t("Create")}</Button></>}>
      <input className={cx("field", name && !valid && "invalid")} autoFocus value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Enter" && valid && go()} placeholder="feature/…" />
      <div className="small subtle">{t("The new branch is checked out right away.")}</div>
    </Dialog>
  );
}

function StashDialog() {
  const t = useT();
  const [msg, setMsg] = useState("");
  const [untracked, setUntracked] = useState(true);
  const go = () => { close(); gitOp({ op: "stash", message: msg, includeUntracked: untracked }, t("Changes stashed")); };
  return (
    <Dialog title={t("Stash Changes")} onClose={close} width={460}
      footer={<><Button onClick={close}>{t("Cancel")}</Button><Button variant="primary" onClick={go}>{t("Create Stash")}</Button></>}>
      <input className="field" autoFocus value={msg} onChange={(e) => setMsg(e.target.value)} placeholder={t("Message")} onKeyDown={(e) => e.key === "Enter" && go()} />
      <Check on={untracked} onChange={setUntracked} label={t("Include untracked files")} />
    </Dialog>
  );
}

function FindInFilesDialog({ data }: { data?: { mask?: string } }) {
  const t = useT();
  const [text, setText] = useState(() => window.getSelection()?.toString().slice(0, 200) ?? "");
  const [caseSensitive, setCase] = useState(false);
  const [wholeWords, setWords] = useState(false);
  const [regex, setRegex] = useState(false);
  const [mask, setMask] = useState(data?.mask ?? "");
  const go = () => { close(); findInFiles({ text, caseSensitive, wholeWords, regex, mask: mask || undefined }); };
  return (
    <Dialog title={t("Find in Files")} onClose={close} width={560}
      footer={<><Button onClick={close}>{t("Cancel")}</Button><Button variant="primary" disabled={!text} onClick={go}>{t("Find")}</Button></>}>
      <input className="field" autoFocus value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === "Enter" && text && go()} placeholder={t("Text to find")} />
      <div className="row" style={{ gap: 14 }}>
        <Check on={caseSensitive} onChange={setCase} label={t("Match case")} />
        <Check on={wholeWords} onChange={setWords} label={t("Words")} />
        <Check on={regex} onChange={setRegex} label={t("Regex")} />
      </div>
      <input className="field" value={mask} onChange={(e) => setMask(e.target.value)} placeholder={t("File mask, e.g. *.ts or src/**")} />
    </Dialog>
  );
}

function NewSpecDialog() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [name, setName] = useState("");
  const [idea, setIdea] = useState("");
  const [kind, setKind] = useState("feature");
  const [guided, setGuided] = useState(true);
  const [issues, setIssues] = useState<Issue[] | null>(null);
  const [issue, setIssue] = useState<Issue | null>(null);
  const loadIssues = async () => {
    const list = await attempt(() => api.ciIssues(root), "Can't load the issues");
    setIssues(list ?? []);
  };
  const pick = (n: string) => {
    const i = issues?.find((x) => String(x.number) === n) ?? null;
    setIssue(i);
    if (i) {
      setName(i.title);
      setIdea(`${i.title}\n\n${i.body}`.trim());
      if (/\b(bug|fix|error|fehler)\b/i.test(i.title)) setKind("bugfix");
    }
  };
  const go = async () => {
    const link = issue ? { number: issue.number, title: issue.title, url: issue.url } : undefined;
    const spec = await attempt(() => api.specCreate(root, name.trim(), idea.trim(), kind, guided, link), "Can't create the spec");
    if (!spec) return;
    close();
    await reloadSpecs();
    openSpec(spec);
  };
  return (
    <Dialog title={t("New Spec")} onClose={close} width={600}
      footer={<><Button onClick={close}>{t("Cancel")}</Button><Button variant="primary" disabled={!name.trim() || !idea.trim()} onClick={go}>{t("Create")}</Button></>}>
      <div className="form-grid">
        <label>{t("Issue")}</label>
        {issues === null ? (
          <div className="row"><Button small icon="download" onClick={loadIssues}>{t("Start from an Issue…")}</Button></div>
        ) : (
          <select className="select" value={issue ? String(issue.number) : ""} onChange={(e) => pick(e.target.value)}>
            <option value="">{issues.length ? t("(none)") : t("No open issues")}</option>
            {issues.map((i) => <option key={i.number} value={i.number}>#{i.number} {i.title}</option>)}
          </select>
        )}
        <label>{t("Name")}</label>
        <input className="field" autoFocus value={name} onChange={(e) => setName(e.target.value)} placeholder={t("e.g. Login with SSO")} />
        <label>{t("Type")}</label>
        <select className="select" value={kind} onChange={(e) => setKind(e.target.value)}>
          <option value="feature">{t("Feature")}</option>
          <option value="bugfix">{t("Bugfix")}</option>
          <option value="refactor">{t("Refactoring")}</option>
        </select>
      </div>
      <textarea className="field" rows={7} value={idea} onChange={(e) => setIdea(e.target.value)} placeholder={t("Describe what should be built and why…")} />
      <Check on={guided} onChange={setGuided} label={t("Guided (KissSDD): functional and technical spec, plan, reviews, implementation, commit")} />
      {!guided && <span className="small subtle">{t("Free: requirements, design and tasks as in Kiro.")}</span>}
    </Dialog>
  );
}

function NewHookDialog() {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [templates, setTemplates] = useState<Awaited<ReturnType<typeof api.hookTemplates>>>([]);
  const [name, setName] = useState("");
  const [trigger, setTrigger] = useState<HookTrigger>("FileSave");
  const [matcher, setMatcher] = useState("");
  const [isCommand, setIsCommand] = useState(false);
  const [body, setBody] = useState("");
  useEffect(() => { api.hookTemplates().then(setTemplates).catch(() => {}); }, []);
  const go = async () => {
    const ok = await attempt(() => api.hookCreate(root, { name, trigger, matcher: matcher || undefined, body, isCommand }), "Can't create the hook");
    if (ok !== undefined) close();
  };
  return (
    <Dialog title={t("New Agent Hook")} onClose={close} width={620}
      footer={<><Button onClick={close}>{t("Cancel")}</Button><Button variant="primary" disabled={!name || !body} onClick={go}>{t("Create")}</Button></>}>
      {templates.length > 0 && (
        <div className="row" style={{ flexWrap: "wrap", gap: 4 }}>
          <span className="small subtle">{t("Templates")}:</span>
          {templates.map((tp) => (
            <button key={tp.id} className="chip button" onClick={() => { setName(tp.title); setTrigger(tp.trigger); setMatcher(tp.matcher); setIsCommand(tp.isCommand); setBody(tp.body); }}>{tp.title}</button>
          ))}
        </div>
      )}
      <div className="form-grid">
        <label>{t("Name")}</label>
        <input className="field" autoFocus value={name} onChange={(e) => setName(e.target.value)} />
        <label>{t("Trigger")}</label>
        <select className="select" value={trigger} onChange={(e) => setTrigger(e.target.value as HookTrigger)}>
          <option value="FileSave">{t("On file save")}</option>
          <option value="FileCreate">{t("On file create")}</option>
          <option value="FileDelete">{t("On file delete")}</option>
          <option value="Stop">{t("When the agent stops")}</option>
          <option value="Manual">{t("Manual")}</option>
        </select>
        <label>{t("Files")}</label>
        <input className="field mono" value={matcher} onChange={(e) => setMatcher(e.target.value)} placeholder="**/*.ts" disabled={trigger === "Stop" || trigger === "Manual"} />
        <label>{t("Action")}</label>
        <div className="row" style={{ gap: 14 }}>
          <Check on={!isCommand} onChange={() => setIsCommand(false)} label={t("Agent prompt")} />
          <Check on={isCommand} onChange={() => setIsCommand(true)} label={t("Shell command")} />
        </div>
      </div>
      <textarea className={cx("field", isCommand && "mono")} rows={6} value={body} onChange={(e) => setBody(e.target.value)} placeholder={isCommand ? "npm run lint -- --fix" : t("What should the agent do?")} />
    </Dialog>
  );
}

function TokenDialog({ remote }: { remote: CIRemoteInfo }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [read, setRead] = useState("");
  const [write, setWrite] = useState("");
  const go = async () => {
    if (read) await attempt(() => api.ciTokenSave(root, false, read.trim()));
    if (write) await attempt(() => api.ciTokenSave(root, true, write.trim()));
    close();
    notify("success", t("Token saved in the Keychain"));
    set((s) => ({ git: s.git ? { ...s.git } : s.git }));
  };
  return (
    <Dialog title={`${remote.provider} ${t("Access Tokens")}`} onClose={close} width={560}
      footer={<><Button onClick={close}>{t("Cancel")}</Button><Button variant="primary" disabled={!read && !write} onClick={go}>{t("Save")}</Button></>}>
      <div className="small muted">{remote.path} · {t("Tokens are stored in the macOS Keychain.")}</div>
      <div className="form-grid">
        <label>{t("Read token")}</label>
        <div className="row">
          <input className="field grow" type="password" value={read} onChange={(e) => setRead(e.target.value)} placeholder={remote.hasReadToken ? "••••••••" : ""} />
          <button className="link small" onClick={() => openUrl(remote.readTokenPage)}>{t("Create…")}</button>
        </div>
        <label>{t("Write token")}</label>
        <div className="row">
          <input className="field grow" type="password" value={write} onChange={(e) => setWrite(e.target.value)} placeholder={remote.hasWriteToken ? "••••••••" : t("optional: retry, merge, comment")} />
          <button className="link small" onClick={() => openUrl(remote.writeTokenPage)}>{t("Create…")}</button>
        </div>
      </div>
      {(remote.hasReadToken || remote.hasWriteToken) && (
        <div><Button small onClick={async () => { await api.ciTokenDelete(root, false).catch(() => {}); await api.ciTokenDelete(root, true).catch(() => {}); close(); }}>{t("Remove Tokens")}</Button></div>
      )}
    </Dialog>
  );
}

function CreateCRDialog({ remote }: { remote: CIRemoteInfo }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const branch = useStore((s) => s.git?.branch ?? "");
  const [title, setTitle] = useState(() => get().git?.recentCommits[0] ?? "");
  const [description, setDescription] = useState("");
  const [target, setTarget] = useState("main");
  const [draft, setDraft] = useState(false);
  const noun = remote.provider === "GitLab" ? t("Merge Request") : t("Pull Request");
  const go = async () => {
    const url = await attempt(() => api.crCreate(root, { title, description, source: branch, target, draft }), `Can't create the ${noun}`);
    if (url === undefined) return;
    close();
    notify("success", `${noun} ${t("created")}`, title, url ? { label: t("Open in Browser"), run: () => openUrl(url) } : undefined);
  };
  return (
    <Dialog title={`${t("New")} ${noun}`} onClose={close} width={620}
      footer={<><Button onClick={close}>{t("Cancel")}</Button><Button variant="primary" disabled={!title || !target} onClick={go}>{t("Create")}</Button></>}>
      <div className="row small"><span className="ref-label">{branch}</span> → <input className="field" style={{ width: 200 }} value={target} onChange={(e) => setTarget(e.target.value)} /></div>
      <input className="field" autoFocus value={title} onChange={(e) => setTitle(e.target.value)} placeholder={t("Title")} />
      <textarea className="field" rows={8} value={description} onChange={(e) => setDescription(e.target.value)} placeholder={t("Description (Markdown)")} />
      <Check on={draft} onChange={setDraft} label={t("Draft")} />
    </Dialog>
  );
}

/** Hosts the dialog in `state.dialog`. */
export function Dialogs() {
  const dialog = useStore((s) => s.dialog);
  useEffect(() => {
    if (dialog?.kind === "update") { set({ dialog: null }); update(); }
  }, [dialog]);
  if (!dialog) return null;
  const data = dialog.data as never;
  switch (dialog.kind) {
    case "confirm": return <ConfirmDialog d={data} />;
    case "input": return <InputDialog d={data} />;
    case "startAgent": return <StartAgentDialog data={data} />;
    case "checkpoints": return <CheckpointsDialog />;
    case "clone": return <CloneDialog />;
    case "newBranch": return <NewBranchDialog />;
    case "stash": return <StashDialog />;
    case "findInFiles": return <FindInFilesDialog data={data} />;
    case "newSpec": return <NewSpecDialog />;
    case "newHook": return <NewHookDialog />;
    case "ciToken": return <TokenDialog remote={data} />;
    case "createCR": return <CreateCRDialog remote={data} />;
    case "newContainer": return <NewContainerDialog data={data} />;
    case "whatsNew": return <Suspense fallback={null}><WhatsNewDialog data={data} /></Suspense>;
    default: return null;
  }
}
