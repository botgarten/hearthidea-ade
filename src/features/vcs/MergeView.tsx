import { useEffect, useMemo, useState } from "react";
import { api } from "../../lib/ipc";
import { useStore } from "../../lib/store";
import { attempt, closeTab, notify, openFile, refreshGit, sendToAgent } from "../../lib/actions";
import { confirmDialog } from "../../lib/prompt";
import { Button, Empty, Icon, cx } from "../../ui";
import { t, useT } from "../../lib/i18n";
import { joinResult, parseConflicts, type Segment } from "./conflicts";

type Conflict = Extract<Segment, { type: "conflict" }>;
const bare = (lines: string[]) => lines.map((l) => l.replace(/\r$/, "")).join("\n");

function Side({ label, lines, chosen, onPick }: { label: string; lines: string[]; chosen: boolean; onPick: () => void }) {
  return (
    <div className={cx("mc-side", chosen && "chosen")}>
      <div className="mc-head">
        <span className="grow ellipsis small" title={label}>{label}</span>
        <Button small onClick={onPick}>{t("Accept")}</Button>
      </div>
      <pre className="mc-code selectable">{lines.length ? bare(lines) : <span className="subtle">{t("(empty)")}</span>}</pre>
    </div>
  );
}

function ConflictCard({ c, n, total, value, onChange }: { c: Conflict; n: number; total: number; value: string[] | null; onChange: (v: string[] | null) => void }) {
  const eol = [...c.ours, ...c.theirs].some((l) => l.endsWith("\r")) ? "\r" : "";
  const is = (l: string[]) => value !== null && value.join("\n") === l.join("\n");
  return (
    <section className={cx("mc", value !== null && "done")} aria-label={`${t("Conflict")} ${n}/${total}`}>
      <div className="mc-title">
        <Icon name={value !== null ? "checkmark" : "warning"} size={14} />
        <strong className="grow">{t("Conflict")} {n}/{total}</strong>
        <Button small onClick={() => onChange([...c.ours, ...c.theirs])}>{t("Accept Both")}</Button>
        {value !== null && <Button small onClick={() => onChange(null)}>{t("Undo")}</Button>}
      </div>
      <div className="mc-sides">
        <Side label={`${t("Yours")} · ${c.oursLabel}`} lines={c.ours} chosen={is(c.ours)} onPick={() => onChange(c.ours)} />
        <Side label={`${t("Theirs")} · ${c.theirsLabel}`} lines={c.theirs} chosen={is(c.theirs)} onPick={() => onChange(c.theirs)} />
      </div>
      {value !== null && (
        <label className="mc-result">
          <span className="small subtle">{t("Result (editable)")}</span>
          <textarea className="mono" spellCheck={false} rows={Math.min(16, Math.max(1, value.length))} value={bare(value)}
            onChange={(e) => onChange(e.target.value === "" ? [] : e.target.value.split("\n").map((l) => l + eol))} />
        </label>
      )}
    </section>
  );
}

/** Unchanged lines between conflicts: a little context, the rest on demand. */
function Context({ lines }: { lines: string[] }) {
  const [all, setAll] = useState(false);
  if (all || lines.length <= 8) return <pre className="mc-context selectable">{bare(lines)}</pre>;
  return (
    <>
      <pre className="mc-context selectable">{bare(lines.slice(0, 3))}</pre>
      <button className="mc-more" onClick={() => setAll(true)}>{t("Show {n} unchanged lines").replace("{n}", String(lines.length - 6))}</button>
      <pre className="mc-context selectable">{bare(lines.slice(-3))}</pre>
    </>
  );
}

/** Resolves the merge conflicts of one file. */
export function MergeView({ tabId, path }: { tabId: string; path: string }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const code = useStore((s) => s.git?.changes.find((c) => c.path === path && c.conflict)?.code);
  const loaded = useStore((s) => !!s.git);
  const [text, setText] = useState<string | null | undefined>(undefined);
  const [results, setResults] = useState<(string[] | null)[]>([]);
  const [busy, setBusy] = useState(false);
  const load = () => api.read(root, path).then((f) => setText(f.text ?? null), () => setText(null));
  useEffect(() => { load(); }, [root, path]);
  const segments = useMemo(() => (text == null ? null : parseConflicts(text)), [text]);
  const conflicts = useMemo(() => (segments ?? []).filter((s): s is Conflict => s.type === "conflict"), [segments]);
  useEffect(() => setResults(conflicts.map(() => null)), [conflicts]);

  if (text === undefined || !loaded) return <div className="editor-body" />;
  if (!code) {
    return <Empty title={t("This file has no conflict any more.")}><Button onClick={() => { closeTab(tabId); openFile(path); }}>{t("Open File")}</Button></Empty>;
  }
  const finish = async (f: () => Promise<unknown>) => {
    setBusy(true);
    const ok = await attempt(() => f().then(() => true), "Can't resolve the conflict");
    setBusy(false);
    refreshGit();
    if (!ok) return;
    closeTab(tabId);
    notify("success", t("Conflict resolved"), path);
  };
  const askAgent = () => sendToAgent(`Please resolve the Git merge conflict in ${path}: keep the intent of both sides, remove the conflict markers and explain briefly what you decided. Do not commit.`);

  if (!conflicts.length) {
    const deleted = code === "DU" || code === "UD" || code === "DD";
    const what = code === "DU" ? t("You deleted this file, the other branch changed it.") : code === "UD" ? t("You changed this file, the other branch deleted it.") : t("There are no conflict markers HIDE can work with in this file.");
    return (
      <Empty title={path.split("/").pop()!}>
        <p>{what}</p>
        <div className="row">
          {text !== null && <Button onClick={() => openFile(path)}>{t("Open File")}</Button>}
          {text !== null && <Button variant="primary" disabled={busy} onClick={() => finish(() => api.gitStage(root, [path]))}>{deleted ? t("Keep the File") : t("Mark as Resolved")}</Button>}
          {deleted && (
            <Button disabled={busy} onClick={async () => {
              if (text !== null && !(await confirmDialog(t("Delete the File"), path, { ok: t("Delete"), danger: true }))) return;
              finish(async () => { if (text !== null) await api.trash(root, [path]); await api.gitStage(root, [path]); });
            }}>{t("Delete the File")}</Button>
          )}
        </div>
      </Empty>
    );
  }
  const open = results.filter((r) => r === null).length;
  const apply = () => finish(async () => {
    // An agent may have worked on the file in the meantime.
    const now = (await api.read(root, path)).text;
    if (now !== text) { await load(); throw new Error(t("The file changed in the meantime. Please check it again.")); }
    await api.write(root, path, joinResult(segments!, results as string[][]));
    await api.gitStage(root, [path]);
  });
  let n = -1;
  return (
    <div className="col fill">
      <div className="toolbar mc-bar">
        <Icon name="merge" />
        <span className="ellipsis" title={path}>{path}</span>
        <span className={cx("chip", open > 0 && "warning")}>{open ? t("{n} open").replace("{n}", String(open)) : t("All decided")}</span>
        <span className="grow" />
        <Button small onClick={() => setResults(conflicts.map((c) => c.ours))}>{t("All Yours")}</Button>
        <Button small onClick={() => setResults(conflicts.map((c) => c.theirs))}>{t("All Theirs")}</Button>
        <Button small onClick={askAgent}>{t("Ask Agent")}</Button>
        <Button small variant="primary" disabled={busy || open > 0} onClick={apply}>{t("Save and Mark as Resolved")}</Button>
      </div>
      <div className="fill mc-list">
        {segments!.map((s, i) => {
          if (s.type === "text") return <Context key={i} lines={s.lines} />;
          const k = ++n;
          return <ConflictCard key={i} c={s} n={k + 1} total={conflicts.length} value={results[k] ?? null} onChange={(v) => setResults((r) => conflicts.map((_, j) => (j === k ? v : r[j] ?? null)))} />;
        })}
      </div>
    </div>
  );
}
