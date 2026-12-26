// Native chat for agents that speak the Agent Client Protocol (experimental: GitHub Copilot
// CLI; Claude Code and Codex through their own protocols, translated in the backend). The agent still runs in the nono sandbox; this only replaces the terminal.
import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { marked } from "marked";
import DOMPurify from "dompurify";
import { api, type AgentKind, type ChatCommand, type ChatImage, type ChatDiff, type ChatItem, type ConfigOption, type JsonSchema, type RunView } from "../../lib/ipc";
import { set, useStore } from "../../lib/store";
import { attempt, notify, openFile } from "../../lib/actions";
import { restoreCheckpoint, showCheckpointDiff } from "./checkpoints";
import { imageFiles, readImage } from "./chatImages";
import { Button, Icon, IconButton, agentIcon, cx, type IconName } from "../../ui";
import { useT, t } from "../../lib/i18n";
import { chatMetaChanged, useChat } from "./chatStore";

// GitHub-flavoured, with single line breaks kept, as the agents' CLIs show their answers.
const md = (s: string) => DOMPurify.sanitize(marked.parse(s, { async: false, gfm: true, breaks: true }) as string);

/** Copilot ends a turn with a `task_complete` tool: its summary is the answer (see chat.rs). */
export function isCompletion(title: string) {
  return ["task complete", "task completion", "task completed", "complete task"].includes(title.trim().toLowerCase().replace(/[_-]/g, " "));
}

function relative(path: string, root: string) {
  return root && path.startsWith(root + "/") ? path.slice(root.length + 1) : path;
}

const TOOL_ICON: Record<string, IconName> = {
  read: "show", edit: "edit", delete: "delete", move: "edit", search: "search", execute: "terminal",
  think: "ai", fetch: "web", switch_mode: "settings", other: "more-horizontal",
};

// ---------- Diffs ----------

type Line = { kind: " " | "+" | "-"; text: string };

/** Line diff (LCS); falls back to "all removed, all added" for very large texts. */
export function lineDiff(a: string, b: string): Line[] {
  const x = a ? a.split("\n") : [];
  const y = b ? b.split("\n") : [];
  if (x.length * y.length > 400_000) return [...x.map((text) => ({ kind: "-" as const, text })), ...y.map((text) => ({ kind: "+" as const, text }))];
  const n = x.length, m = y.length;
  const dp = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) dp[i][j] = x[i] === y[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
  const out: Line[] = [];
  let i = 0, j = 0;
  while (i < n && j < m) {
    if (x[i] === y[j]) { out.push({ kind: " ", text: x[i] }); i++; j++; }
    else if (dp[i + 1][j] >= dp[i][j + 1]) out.push({ kind: "-", text: x[i++] });
    else out.push({ kind: "+", text: y[j++] });
  }
  while (i < n) out.push({ kind: "-", text: x[i++] });
  while (j < m) out.push({ kind: "+", text: y[j++] });
  return out;
}

/** Changed lines with up to three lines of context; long unchanged runs fold. */
function hunks(lines: Line[]): (Line | { kind: "…"; text: string })[] {
  const keep = lines.map((l, i) => l.kind !== " " || lines.slice(Math.max(0, i - 3), i + 4).some((o) => o.kind !== " "));
  const out: (Line | { kind: "…"; text: string })[] = [];
  let skipped = 0;
  lines.forEach((l, i) => {
    if (keep[i]) {
      if (skipped) out.push({ kind: "…", text: t("{n} unchanged lines").replace("{n}", String(skipped)) });
      skipped = 0;
      out.push(l);
    } else skipped++;
  });
  if (skipped) out.push({ kind: "…", text: t("{n} unchanged lines").replace("{n}", String(skipped)) });
  return out;
}

function DiffView({ d, root }: { d: ChatDiff; root: string }) {
  const lines = useMemo(() => hunks(lineDiff(d.oldText ?? "", d.newText)), [d.oldText, d.newText]);
  const added = lines.filter((l) => l.kind === "+").length;
  const removed = lines.filter((l) => l.kind === "-").length;
  return (
    <div className="chat-diff">
      <div className="chat-diff-head">
        <button className="link mono ellipsis" onClick={() => openFile(d.path)} title={d.path}>{relative(d.path, root)}</button>
        {d.oldText == null && <span className="chip success">{t("new")}</span>}
        <span className="grow" />
        <span className="diff-add">+{added}</span>
        <span className="diff-del">−{removed}</span>
      </div>
      <pre className="chat-diff-body">
        {lines.map((l, i) => (
          <div key={i} className={cx("dl", l.kind === "+" && "add", l.kind === "-" && "del", l.kind === "…" && "fold")}>
            <span className="dl-sign">{l.kind === "…" ? "" : l.kind}</span>{l.text || " "}
          </div>
        ))}
      </pre>
    </div>
  );
}

// ---------- Items ----------

function ToolCard({ item, root }: { item: Extract<ChatItem, { type: "tool" }>; root: string }) {
  const [open, setOpen] = useState(false);
  const running = item.status === "pending" || item.status === "in_progress";
  const failed = item.status === "failed";
  const hasBody = !!item.output || item.diffs.length > 0;
  useEffect(() => { if (item.diffs.length && !failed) setOpen(true); }, [item.diffs.length]);
  return (
    <div className={cx("chat-tool", failed && "failed")}>
      <button className="chat-tool-head" onClick={() => hasBody && setOpen(!open)} aria-expanded={open} disabled={!hasBody}>
        <Icon name={hasBody ? (open ? "chevron-down" : "chevron-right") : TOOL_ICON[item.kind] ?? "more-horizontal"} size={14} />
        <span className="ellipsis grow" title={item.title}>{item.title}</span>
        {item.locations.length > 0 && !item.diffs.length && (
          <span className="link small mono ellipsis chat-tool-loc" onClick={(e) => { e.stopPropagation(); openFile(item.locations[0]); }}>{relative(item.locations[0], root)}</span>
        )}
        {running ? <Icon name="refresh" size={14} className="spin" /> : failed ? <Icon name="error" size={14} /> : <Icon name="checkmark" size={14} className="chat-ok" />}
      </button>
      {open && hasBody && (
        <div className="chat-tool-body">
          {item.diffs.map((d, i) => <DiffView key={i} d={d} root={root} />)}
          {item.output && <pre className="chat-output selectable">{item.output}</pre>}
        </div>
      )}
    </div>
  );
}

function PlanCard({ item }: { item: Extract<ChatItem, { type: "plan" }> }) {
  const done = item.entries.filter((e) => e.status === "completed").length;
  return (
    <div className="chat-plan">
      <div className="chat-plan-head"><Icon name="todo" size={14} /><span>{t("Plan")}</span><span className="subtle small">{done}/{item.entries.length}</span></div>
      {item.entries.map((e, i) => (
        <div key={i} className={cx("chat-plan-entry", e.status)}>
          <Icon name={e.status === "completed" ? "test-passed" : e.status === "in_progress" ? "run-play" : "test-pending"} size={14} />
          <span>{e.content}</span>
        </div>
      ))}
    </div>
  );
}

function PermissionCard({ runId, item }: { runId: string; item: Extract<ChatItem, { type: "permission" }> }) {
  const [busy, setBusy] = useState(false);
  const answer = async (option: string | null) => {
    setBusy(true);
    await attempt(() => api.agentChatPermission(runId, item.id, option), t("Can't send the answer"));
    setBusy(false);
  };
  const chosen = item.options.find((o) => o.optionId === item.choice);
  if (item.choice) {
    const allowed = chosen?.kind.startsWith("allow");
    return (
      <div className="chat-permission answered">
        <Icon name={allowed ? "checkmark" : "close"} size={14} />
        <span className="ellipsis">{item.title}</span>
        <span className="subtle small">· {chosen ? t(chosen.name) : t("Cancelled")}</span>
      </div>
    );
  }
  return (
    <div className="chat-permission">
      <div className="row"><Icon name="warning" size={16} /><strong className="grow">{t("Allow this action?")}</strong></div>
      <div className="chat-permission-title selectable">{t(item.title)}</div>
      <div className="row wrap">
        {item.options.map((o) => (
          <Button key={o.optionId} small disabled={busy} variant={o.kind === "allow_once" ? "primary" : "secondary"} onClick={() => answer(o.optionId)}>{t(o.name)}</Button>
        ))}
      </div>
    </div>
  );
}

function fieldsOf(schema: JsonSchema) {
  return Object.entries(schema.properties ?? {});
}

function QuestionCard({ runId, item }: { runId: string; item: Extract<ChatItem, { type: "question" }> }) {
  const [values, setValues] = useState<Record<string, unknown>>(() =>
    Object.fromEntries(fieldsOf(item.schema).map(([k, f]) => [k, f.default ?? (f.type === "boolean" ? false : "")])));
  const [busy, setBusy] = useState(false);
  const send = async (action: "accept" | "decline") => {
    setBusy(true);
    const content = Object.fromEntries(Object.entries(values).map(([k, v]) => {
      const f = item.schema.properties?.[k];
      return [k, (f?.type === "number" || f?.type === "integer") && v !== "" ? Number(v) : v];
    }));
    await attempt(() => api.agentChatAnswer(runId, item.id, action, action === "accept" ? content : undefined), t("Can't send the answer"));
    setBusy(false);
  };
  if (item.answer) {
    return (
      <div className="chat-permission answered">
        <Icon name="help" size={14} /><span className="ellipsis">{item.message}</span><span className="subtle small">· {item.answer}</span>
      </div>
    );
  }
  const required = new Set(item.schema.required ?? []);
  const missing = [...required].some((k) => values[k] === "" || values[k] == null);
  return (
    <div className="chat-permission">
      <div className="row"><Icon name="help" size={16} /><strong className="grow selectable">{item.message}</strong></div>
      <div className="chat-form">
        {fieldsOf(item.schema).map(([k, f]) => {
          const choices = f.enum?.map((v) => ({ value: v, label: v })) ?? f.oneOf?.map((o) => ({ value: o.const, label: o.title ?? o.const }));
          const label = <span className="small">{f.title ?? k}{required.has(k) ? " *" : ""}</span>;
          if (f.type === "boolean") {
            return <label key={k} className="row"><input type="checkbox" checked={!!values[k]} onChange={(e) => setValues({ ...values, [k]: e.target.checked })} />{label}</label>;
          }
          return (
            <label key={k} className="col">
              {label}
              {f.description && <span className="subtle small">{f.description}</span>}
              {choices ? (
                <select className="select" value={String(values[k] ?? "")} onChange={(e) => setValues({ ...values, [k]: e.target.value })}>
                  <option value="">—</option>
                  {choices.map((c) => <option key={c.value} value={c.value}>{c.label}</option>)}
                </select>
              ) : (
                <input className="field" type={f.type === "number" || f.type === "integer" ? "number" : "text"} value={String(values[k] ?? "")}
                  onChange={(e) => setValues({ ...values, [k]: e.target.value })} />
              )}
            </label>
          );
        })}
      </div>
      <div className="row">
        <Button small variant="primary" disabled={busy || missing} onClick={() => send("accept")}>{t("Answer")}</Button>
        <Button small disabled={busy} onClick={() => send("decline")}>{t("Decline")}</Button>
      </div>
    </div>
  );
}

const Item = memo(function Item({ runId, item, root, login }: { runId: string; item: ChatItem; root: string; login?: AgentKind }) {
  switch (item.type) {
    case "user":
      return (
        <div className="chat-msg user">
          {item.text && <div className="chat-bubble selectable">{item.text}</div>}
          {!!item.images && <div className="subtle small row"><Icon name="file-image" size={14} />{item.images === 1 ? t("1 image") : `${item.images} ${t("images")}`}</div>}
          {item.checkpoint && (
            <div className="chat-checkpoint">
              <button className="link small" onClick={() => showCheckpointDiff(root, item.checkpoint!)}>{t("Changes since")}</button>
              <button className="link small" onClick={() => restoreCheckpoint(root, item.checkpoint!)}>{t("Restore files…")}</button>
            </div>
          )}
          {item.steered && <div className="subtle small chat-steered">{t("Added to the running turn")}</div>}
        </div>
      );
    case "agent":
      return <div className="chat-msg agent md-preview selectable" dangerouslySetInnerHTML={{ __html: md(item.text) }} />;
    case "thought":
      return (
        <details className="chat-thought">
          <summary><Icon name="ai" size={14} />{t("Thinking")}</summary>
          <div className="md-preview selectable" dangerouslySetInnerHTML={{ __html: md(item.text) }} />
        </details>
      );
    case "tool":
      if (isCompletion(item.title)) {
        return item.output.trim() ? <div className="chat-msg agent md-preview selectable" dangerouslySetInnerHTML={{ __html: md(item.output) }} /> : null;
      }
      return <ToolCard item={item} root={root} />;
    case "plan":
      return <PlanCard item={item} />;
    case "permission":
      return <PermissionCard runId={runId} item={item} />;
    case "question":
      return <QuestionCard runId={runId} item={item} />;
    case "notice":
      return (
        <div className={cx("chat-notice", item.level)}>
          <Icon name={item.level === "error" ? "error" : item.level === "warning" ? "warning" : "info"} size={14} />
          <span className="grow selectable">{t(item.text)}</span>
          {item.level === "error" && login && <LoginButton kind={login} />}
        </div>
      );
  }
});

function LoginButton({ kind }: { kind: AgentKind }) {
  return <Button small onClick={() => set({ dialog: { kind: "startAgent", data: { kind, login: true } } })}>{t("Log In…")}</Button>;
}

// ---------- Composer ----------

function OptionPicker({ runId, o, disabled }: { runId: string; o: ConfigOption; disabled: boolean }) {
  const cur = o.choices.find((c) => c.value === o.current);
  const change = async (value: string) => {
    const meta = await attempt(() => api.agentChatSetOption(runId, o.id, value), t("Can't change the setting"));
    if (meta) chatMetaChanged(runId, meta);
  };
  const groups = [...new Set(o.choices.map((c) => c.group ?? ""))];
  const opt = (c: ConfigOption["choices"][number]) => (
    <option key={c.value} value={c.value} title={c.description ? t(c.description) : undefined}>{t(c.name)}{c.badge ? ` · ${c.badge}` : ""}</option>
  );
  return (
    <label className="chat-option" title={[o.name, cur?.description ?? o.description].filter(Boolean).join(" — ")}>
      <span className="chat-option-name">{t(o.name)}</span>
      <select className="chat-select" value={o.current} disabled={disabled} onChange={(e) => change(e.target.value)}>
        {!cur && <option value={o.current}>{o.current || "—"}</option>}
        {groups.length > 1
          ? groups.map((g) => <optgroup key={g} label={g}>{o.choices.filter((c) => (c.group ?? "") === g).map(opt)}</optgroup>)
          : o.choices.map(opt)}
      </select>
    </label>
  );
}

function Usage({ used, size }: { used: number; size: number }) {
  const pct = Math.min(100, Math.round((used / size) * 100));
  return (
    <span className="chat-usage" title={t("Context window: {used} of {size} tokens").replace("{used}", used.toLocaleString()).replace("{size}", size.toLocaleString())}>
      <span className="chat-usage-bar"><span style={{ width: `${pct}%` }} className={cx(pct > 85 && "high")} /></span>
      {pct}%
    </span>
  );
}

function Composer({ run, commands, busy, steering, connected, options, canImage }: {
  run: RunView; commands: ChatCommand[]; busy: boolean; steering: boolean; connected: boolean; options: ConfigOption[]; canImage: boolean;
}) {
  const [images, setImages] = useState<ChatImage[]>([]);
  const picker = useRef<HTMLInputElement>(null);
  const [text, setText] = useState(() => sessionStorage.getItem(`hearth2:draft:${run.id}`) ?? "");
  const [pick, setPick] = useState(0);
  const ref = useRef<HTMLTextAreaElement>(null);
  useEffect(() => { sessionStorage.setItem(`hearth2:draft:${run.id}`, text); }, [text, run.id]);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 360)}px`;
  }, [text]);
  useEffect(() => { ref.current?.focus(); }, [run.id]);
  const slash = /^\/(\S*)$/.exec(text);
  const matches = slash ? commands.filter((c) => c.name.startsWith(slash[1])).slice(0, 8) : [];
  useEffect(() => setPick(0), [slash?.[1]]);
  const canSend = run.isRunning && (!!text.trim() || images.length > 0) && (!busy || steering);
  const send = async () => {
    if (!canSend) return;
    const v = text, pics = images;
    setText("");
    setImages([]);
    // The call has no result of its own: undefined means it failed.
    const ok = await attempt(() => api.agentChatSend(run.id, v, pics.length ? pics : undefined).then(() => true), t("Can't send the message"));
    if (!ok) { setText((now) => now || v); setImages((now) => (now.length ? now : pics)); }
  };
  const addImages = async (files: File[]) => {
    if (!files.length) return;
    if (!canImage) return notify("info", connected ? t("This agent can't take images here.") : t("Images can be added once the agent is connected."));
    const read = await attempt(() => Promise.all(files.map(readImage)), t("Can't add the image"));
    if (read) setImages((now) => [...now, ...read].slice(0, 8));
  };
  const complete = (c: ChatCommand) => { setText(`/${c.name} `); ref.current?.focus(); };
  const onKey = (e: React.KeyboardEvent) => {
    if (matches.length) {
      if (e.key === "ArrowDown") { e.preventDefault(); setPick((pick + 1) % matches.length); return; }
      if (e.key === "ArrowUp") { e.preventDefault(); setPick((pick - 1 + matches.length) % matches.length); return; }
      if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey && matches[pick] && slash?.[1] !== matches[pick].name)) {
        e.preventDefault(); complete(matches[pick]); return;
      }
      if (e.key === "Escape") { e.preventDefault(); setText(""); return; }
    }
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); send(); }
    if (e.key === "Escape" && busy) { e.preventDefault(); api.agentChatCancel(run.id).catch(() => {}); }
  };
  const placeholder = !run.isRunning ? t("The session has ended.")
    : !connected ? t("Connecting… you can already type.")
    : busy ? (steering ? t("Add to the running turn…") : t("The agent is working…"))
    : t("Ask {agent} — / for commands").replace("{agent}", run.kindName);
  return (
    <div className="chat-composer">
      {matches.length > 0 && (
        <div className="chat-commands" role="listbox">
          {matches.map((c, i) => (
            <div key={c.name} role="option" aria-selected={i === pick} className={cx("chat-command", i === pick && "selected")}
              onMouseDown={(e) => { e.preventDefault(); complete(c); }} onMouseEnter={() => setPick(i)}>
              <span className="mono">/{c.name}</span>
              {c.hint && <span className="subtle mono small">{c.hint}</span>}
              <span className="subtle small ellipsis grow">{c.description}</span>
            </div>
          ))}
        </div>
      )}
      <div className={cx("chat-input", !run.isRunning && "disabled")}
        onPaste={(e) => { const f = imageFiles(e.clipboardData); if (f.length) { e.preventDefault(); addImages(f); } }}
        onDragOver={(e) => { if (e.dataTransfer.types.includes("Files")) e.preventDefault(); }}
        onDrop={(e) => { const f = imageFiles(e.dataTransfer); if (f.length) { e.preventDefault(); addImages(f); } }}>
        {images.length > 0 && (
          <div className="chat-images">
            {images.map((im, i) => (
              <button key={i} title={t("Remove Image")} aria-label={t("Remove Image")} onClick={() => setImages(images.filter((_, j) => j !== i))}>
                <img src={`data:${im.mimeType};base64,${im.data}`} alt="" /><Icon name="close" size={12} />
              </button>
            ))}
          </div>
        )}
        <textarea ref={ref} rows={3} value={text} placeholder={placeholder} disabled={!run.isRunning} spellCheck
          onChange={(e) => setText(e.target.value)} onKeyDown={onKey} />
        <div className="chat-input-bar">
          {options.map((o) => <OptionPicker key={o.id} runId={run.id} o={o} disabled={!connected || !run.isRunning} />)}
          <span className="chat-send">
          {canImage && <IconButton icon="file-image" title={t("Add Image (or paste it with ⌘V)")} disabled={!run.isRunning} onClick={() => picker.current?.click()} />}
          {canImage && <input ref={picker} type="file" hidden multiple accept="image/png,image/jpeg,image/gif,image/webp" onChange={(e) => { addImages([...(e.target.files ?? [])]); e.target.value = ""; }} />}
          {busy && <IconButton icon="stop" tone="danger" title={t("Stop")} shortcut="Esc" onClick={() => api.agentChatCancel(run.id).catch(() => {})} />}
          <IconButton icon="send" title={busy && steering ? t("Add to the running turn") : t("Send")} shortcut="↩" disabled={!canSend} onClick={send} />
          </span>
        </div>
      </div>
    </div>
  );
}

// ---------- Panel ----------

const SUGGESTIONS = ["Explain the structure of this project.", "Find likely bugs in the uncommitted changes.", "/review", "/plan"];

export function ChatPanel({ run }: { run: RunView }) {
  const t = useT();
  const view = useChat(run.id);
  const root = useStore((s) => s.project?.root ?? run.directory);
  const scroller = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const items = view?.items ?? [];
  const meta = view?.meta;
  // Follow the conversation while the user is at the bottom.
  useLayoutEffect(() => {
    const el = scroller.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [items]);
  const onScroll = () => {
    const el = scroller.current;
    if (el) stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
  };
  const usage = meta?.usage;
  const send = (s: string) => attempt(() => api.agentChatSend(run.id, s), t("Can't send the message"));
  return (
    <div className="chat-panel">
      <div className="chat-scroll" ref={scroller} onScroll={onScroll}>
        {!items.length ? (
          <div className="chat-welcome">
            <Icon name={agentIcon(run.kind)} size={40} />
            <div className="chat-welcome-title">{t("Chat with {agent}").replace("{agent}", run.kindName)}</div>
            <div className="subtle small">{t("Runs in the nono sandbox. Files change in your project; approvals appear here.")}</div>
            {run.isRunning && (
              <div className="chat-suggestions">
                {SUGGESTIONS.filter((s) => !s.startsWith("/") || !meta?.commands.length || meta.commands.some((c) => `/${c.name}` === s)).map((s) => <button key={s} className="chat-suggestion" disabled={!meta?.connected} onClick={() => send(t(s))}>{t(s)}</button>)}
              </div>
            )}
          </div>
        ) : (
          <div className="chat-items">
            {items.map((it) => <Item key={it.id} runId={run.id} item={it} root={root} login={meta?.needsLogin ? run.kind : undefined} />)}
            {meta?.busy && !items.some((i) => (i.type === "permission" && !i.choice) || (i.type === "question" && !i.answer)) && (
              <div className="chat-working"><span className="chat-dots"><i /><i /><i /></span>{t("Working…")}</div>
            )}
          </div>
        )}
      </div>
      <div className="chat-footer">
        <div className="chat-status small subtle">
          {run.isRunning && !meta?.connected && !run.error && <span className="row"><Icon name="refresh" size={12} className="spin" />{t("Connecting…")}</span>}
          {meta?.agent && <span>{meta.agent}</span>}
          <span className="grow" />
          {typeof usage?.used === "number" && typeof usage?.size === "number" && usage.size > 0 && <Usage used={usage.used} size={usage.size} />}
        </div>
        <Composer run={run} commands={meta?.commands ?? []} busy={!!meta?.busy} steering={!!meta?.steering} connected={!!meta?.connected} canImage={!!meta?.images} options={meta?.options ?? []} />
      </div>
    </div>
  );
}
