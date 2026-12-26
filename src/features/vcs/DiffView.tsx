import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { api } from "../../lib/ipc";
import { useStore } from "../../lib/store";
import { attempt, notify, openDiff, openFile, refreshGit, sendToAgent } from "../../lib/actions";
import { Button, Empty, Icon, IconButton, cx } from "../../ui";
import { t, useT } from "../../lib/i18n";
import { confirmDialog } from "../../lib/prompt";
import { kbd } from "../../lib/platform";
import { changeStarts, parseDiff, segments, type DiffLine, type Span } from "./diffModel";
import { highlightDiff } from "./diffHighlight";
import { anchorOf, canComment, commentsOf, placeComments, removeComments, reviewPrompt, saveComment, useComments, type ReviewComment } from "./reviewComments";

function CommentForm({ initial, onSave, onCancel }: { initial: string; onSave: (text: string) => void; onCancel: () => void }) {
  const [text, setText] = useState(initial);
  const save = () => text.trim() && onSave(text.trim());
  return (
    <div className="dc-card">
      <textarea className="field" autoFocus rows={3} value={text} aria-label={t("Comment")} placeholder={t("What should the agent change here?")}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) { e.preventDefault(); save(); }
          if (e.key === "Escape") { e.preventDefault(); onCancel(); }
        }} />
      <div className="row">
        <Button small variant="primary" disabled={!text.trim()} onClick={save} title={kbd("⌘⏎")}>{t("Save Comment")}</Button>
        <Button small onClick={onCancel}>{t("Cancel")}</Button>
      </div>
    </div>
  );
}

function CommentCard({ root, c, lost }: { root: string; c: ReviewComment; lost?: boolean }) {
  const [edit, setEdit] = useState(false);
  if (edit) return <CommentForm initial={c.text} onCancel={() => setEdit(false)} onSave={(text) => { saveComment(root, { ...c, text }); setEdit(false); }} />;
  return (
    <div className="dc-card">
      {lost && <div className="small subtle">{t("The commented line changed:")} <code>{c.code.trim() || `${c.path}:${c.line}`}</code></div>}
      <div className="row top">
        <span className="grow selectable dc-text">{c.text}</span>
        <IconButton icon="edit" size="small" title={t("Edit Comment")} onClick={() => setEdit(true)} />
        <IconButton icon="delete" size="small" title={t("Delete Comment")} onClick={() => removeComments(root, [c.id])} />
      </div>
    </div>
  );
}

/** All comments of the project, whichever diff they were written in, and where they go. */
function ReviewBar({ root }: { root: string }) {
  const comments = useComments(root);
  const runs = useStore((s) => s.runs.filter((r) => r.isRunning && r.directory === s.project?.root && r.purpose === "session" && r.kind !== "shell"));
  const selected = useStore((s) => s.selectedRun);
  const [target, setTarget] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  if (!comments.length) return null;
  const run = runs.find((r) => r.id === target) ?? runs.find((r) => r.id === selected) ?? runs[0];
  const files = new Set(comments.map((c) => c.path)).size;
  const send = async () => {
    setBusy(true);
    const sent = commentsOf(root);
    // Comments stay until the agent has them.
    if (await sendToAgent(reviewPrompt(sent), run?.id)) {
      removeComments(root, sent.map((c) => c.id));
      notify("success", t("Comments sent to the agent"));
    }
    setBusy(false);
  };
  const discard = async () => {
    if (await confirmDialog(t("Discard Comments"), t("Delete all {n} comments?").replace("{n}", String(comments.length)), { ok: t("Delete"), danger: true })) removeComments(root, comments.map((c) => c.id));
  };
  return (
    <div className="review-send">
      <Icon name="agent-chat" />
      <span className="grow ellipsis">{t("{n} comments in {m} files").replace("{n}", String(comments.length)).replace("{m}", String(files))}</span>
      <Button small onClick={discard}>{t("Discard")}</Button>
      {runs.length > 1 && (
        <select className="select" aria-label={t("Session")} value={run?.id} onChange={(e) => setTarget(e.target.value)}>
          {runs.map((r) => <option key={r.id} value={r.id}>{r.title || r.kindName}</option>)}
        </select>
      )}
      <Button small variant="primary" icon="send" disabled={busy} onClick={send}>{run ? t("Send to Agent") : t("Start Agent and Send")}</Button>
    </div>
  );
}

const noSpans: Span[] = [];

/** `review`: lines can be commented for the agent. */
export function DiffLines({ diff, path, review, jump }: { diff: string; path?: string; review?: boolean; jump?: React.RefObject<((d: 1 | -1) => boolean) | null> }) {
  useT();
  const root = useStore((s) => s.project?.root ?? "");
  const lines = useMemo(() => parseDiff(diff, path), [diff, path]);
  const [spans, setSpans] = useState<Map<number, Span[]>>(new Map());
  const [draft, setDraft] = useState<number | null>(null);
  const comments = useComments(root);
  const box = useRef<HTMLDivElement>(null);
  const at = useRef(-1);
  useEffect(() => {
    let alive = true;
    setSpans(new Map());
    setDraft(null);
    at.current = -1;
    highlightDiff(lines).then((s) => { if (alive) setSpans(s); }).catch(() => {});
    return () => { alive = false; };
  }, [lines]);
  const starts = useMemo(() => changeStarts(lines), [lines]);
  const placed = useMemo(() => (review ? placeComments(lines, comments) : null), [review, lines, comments]);
  const go = (d: 1 | -1) => {
    const next = at.current + d;
    if (next < 0 || next >= starts.length) return false;
    at.current = next;
    const el = box.current?.querySelector<HTMLElement>(`[data-i="${starts[next]}"]`);
    el?.scrollIntoView({ block: "center" });
    el?.classList.remove("flash");
    requestAnimationFrame(() => el?.classList.add("flash"));
    return true;
  };
  if (jump) jump.current = go;
  if (!diff.trim()) return <Empty title={t("No changes")} />;
  const code = (l: DiffLine, i: number) => {
    if (l.kind === "hunk" || l.kind === "meta") return l.text;
    return segments(l.text, spans.get(i) ?? noSpans, l.word).map((s, k) => (s.cls || s.word ? <span key={k} className={cx(s.cls, s.word && "dw")}>{s.text}</span> : s.text));
  };
  return (
    <div ref={box} className={cx("diff", review && "review")} tabIndex={0} onKeyDown={(e) => { if (e.key === "F7" && !e.metaKey && !e.altKey) { e.preventDefault(); go(e.shiftKey ? -1 : 1); } }}>
      {placed?.lost.map((c) => <CommentCard key={c.id} root={root} c={c} lost />)}
      {lines.map((l, i) => (
        <Fragment key={i}>
          <div data-i={i} className={cx("dl", l.kind)}>
            <span className="n">{l.old ?? ""}</span>
            <span className="n">{l.neu ?? ""}</span>
            {review && (canComment(l)
              ? <button className="dc-add" title={t("Comment for the Agent")} aria-label={`${t("Comment for the Agent")}: ${t("line")} ${l.neu ?? l.old}`} onClick={() => setDraft(i)}><Icon name="add" size={12} /></button>
              : <span className="dc-add none" />)}
            <span className="s" aria-hidden>{l.kind === "add" ? "+" : l.kind === "del" ? "−" : ""}</span>
            <span className="t">{code(l, i)}</span>
          </div>
          {placed?.at.get(i)?.map((c) => <CommentCard key={c.id} root={root} c={c} />)}
          {draft === i && <CommentForm initial="" onCancel={() => setDraft(null)} onSave={(text) => { saveComment(root, { ...anchorOf(l), text }); setDraft(null); }} />}
        </Fragment>
      ))}
    </div>
  );
}

export function DiffView({ path, staged, untracked, text }: { path: string; staged: boolean; untracked: boolean; text?: string }) {
  const root = useStore((s) => s.project?.root ?? "");
  const tick = useStore((s) => s.git);
  const changes = useStore((s) => s.git?.changes);
  const [diff, setDiff] = useState<string | null>(text ?? null);
  const jump = useRef<((d: 1 | -1) => boolean) | null>(null);
  useEffect(() => {
    if (text !== undefined) return setDiff(text);
    api.gitDiff(root, path, untracked, staged).then(setDiff, () => setDiff(""));
  }, [root, path, staged, untracked, text, tick]);
  const index = changes?.findIndex((c) => c.path === path) ?? -1;
  const file = (d: 1 | -1) => (index < 0 ? undefined : changes?.[index + d]);
  const openChange = (d: 1 | -1) => { const c = file(d); if (c) openDiff(c.path, false, c.code.includes("?")); };
  return (
    <div className="editor-body">
      <div className="toolbar" style={{ borderBottom: "1px solid var(--border)" }}>
        <IconButton icon="chevron-up" title={t("Previous Change")} shortcut="⇧F7" onClick={() => jump.current?.(-1)} />
        <IconButton icon="chevron-down" title={t("Next Change")} shortcut="F7" onClick={() => jump.current?.(1)} />
        {path && !staged && (
          <>
            <IconButton icon="chevron-left" title={t("Previous File")} disabled={!file(-1)} onClick={() => openChange(-1)} />
            <IconButton icon="chevron-right" title={t("Next File")} disabled={!file(1)} onClick={() => openChange(1)} />
          </>
        )}
        {path && (
          <>
            <span className="sep" />
            {staged ? (
              <IconButton icon="remove" title={t("Unstage")} onClick={() => attempt(() => api.gitUnstage(root, [path])).then(refreshGit)} />
            ) : (
              <IconButton icon="add" title={t("Stage")} onClick={() => attempt(() => api.gitStage(root, [path])).then(refreshGit)} />
            )}
            <IconButton icon="edit" title={t("Jump to Source")} shortcut="F4" onClick={() => openFile(path)} />
            <span className="sep" />
            <span className="muted small ellipsis">{path} · {staged ? t("Staged") : t("Local changes")}</span>
          </>
        )}
      </div>
      {diff === null ? <div className="fill" /> : <DiffLines diff={diff} path={path || undefined} review jump={jump} />}
      <ReviewBar root={root} />
    </div>
  );
}
