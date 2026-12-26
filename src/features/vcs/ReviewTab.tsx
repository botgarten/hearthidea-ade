import { useEffect, useState } from "react";
import { marked } from "marked";
import DOMPurify from "dompurify";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type CRComment, type CRDetail, type CRFile } from "../../lib/ipc";
import { useStore } from "../../lib/store";
import { attempt, notify, sendToAgent } from "../../lib/actions";
import { Button, Check, Empty, Icon, IconButton, Tabs, cx } from "../../ui";
import { DiffLines } from "./DiffView";
import { useT } from "../../lib/i18n";
import { statusIcon } from "../ci/status";

const md = (s: string) => DOMPurify.sanitize(marked.parse(s, { async: false }) as string);

/** Pull/Merge Request review tab: overview with discussion, changed files with diffs, review and merge. */
export function ReviewTab({ number }: { number: number }) {
  const t = useT();
  const root = useStore((s) => s.project?.root ?? "");
  const [detail, setDetail] = useState<CRDetail | null>(null);
  const [files, setFiles] = useState<CRFile[]>([]);
  const [comments, setComments] = useState<CRComment[]>([]);
  const [tab, setTab] = useState<"overview" | "files">("overview");
  const [file, setFile] = useState<string | null>(null);
  const [body, setBody] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [merge, setMerge] = useState<{ method: string; deleteSourceBranch: boolean } | null>(null);
  const load = () => {
    api.crDetail(root, number).then(setDetail, (e) => setError(String(e.message ?? e)));
    api.crFiles(root, number).then(setFiles).catch(() => {});
    api.crComments(root, number).then(setComments).catch(() => {});
  };
  useEffect(load, [root, number]);
  if (error) return <Empty title={t("Can't load the request")}>{error}</Empty>;
  if (!detail) return <div className="editor-body" />;
  const s = detail.summary;
  const current = files.find((f) => f.path === file) ?? files[0];
  const review = async (verdict: "approve" | "requestChanges" | "comment") => {
    if (verdict !== "approve" && !body.trim()) return notify("warning", t("Write a comment first"));
    await attempt(() => api.crReview(root, number, verdict, body), "Review failed");
    setBody("");
    load();
  };
  const comment = async () => {
    if (!body.trim()) return;
    await attempt(() => api.crComment(root, number, body, detail.refs), "Comment failed");
    setBody("");
    load();
  };
  const doMerge = async () => {
    if (!merge) return;
    const ok = await attempt(() => api.crMerge(root, number, merge, detail.refs.head), "Merge failed");
    setMerge(null);
    if (ok !== undefined) { notify("success", `#${number} ${t("merged")}`); load(); }
  };
  const threads = comments.filter((c) => !c.anchor);
  return (
    <div className="editor-body">
      <div style={{ padding: "10px 16px 6px", borderBottom: "1px solid var(--border)" }}>
        <div className="row" style={{ gap: 8 }}>
          <Icon name={s.state === "merged" ? "pr-merged" : s.state === "closed" ? "pr-closed" : "pr-open"} size={20} />
          <span style={{ fontSize: 15, fontWeight: 600 }} className="ellipsis grow selectable">{s.title} <span className="subtle">#{s.number}</span></span>
          {s.webUrl && <IconButton icon="external-link" title={t("Open in Browser")} onClick={() => openUrl(s.webUrl!)} />}
          <IconButton icon="refresh" title={t("Refresh")} onClick={load} />
        </div>
        <div className="row small muted" style={{ marginTop: 4, flexWrap: "wrap" }}>
          <span>{s.author}</span>
          <span className="ref-label">{s.source}</span>→<span className="ref-label">{s.target}</span>
          {s.draft && <span className="chip">Draft</span>}
          {detail.pipelineStatus && <span className="row"><Icon name={statusIcon(detail.pipelineStatus)} size={14} /> {detail.pipelineStatus}</span>}
          <span>· {detail.mergeability}</span>
          {detail.approvals.length > 0 && <span className="c-accent">· ✓ {detail.approvals.join(", ")}</span>}
          {detail.changesRequested.length > 0 && <span className="c-warning">· {t("Changes requested by")} {detail.changesRequested.join(", ")}</span>}
        </div>
      </div>
      <div className="row" style={{ padding: "0 8px", borderBottom: "1px solid var(--border)" }}>
        <Tabs items={[{ id: "overview" as const, label: t("Overview") }, { id: "files" as const, label: `${t("Files")} ${files.length}` }]} value={tab} onChange={setTab} />
        <span className="grow" />
        <IconButton icon="ai" title={t("Review with Agent")} onClick={() => sendToAgent(`Review the ${s.source} → ${s.target} change request #${number} ("${s.title}"). Check the diff (git diff ${s.target}...${s.source}) for bugs, missing tests and unclear code. Report findings with file and line.`)} />
      </div>
      {tab === "overview" ? (
        <div className="col fill" style={{ overflow: "auto" }}>
          <div className="md-preview" dangerouslySetInnerHTML={{ __html: md(detail.description || `_${t("No description")}_`) }} />
          <div style={{ padding: "0 28px 12px", maxWidth: 900 }}>
            {threads.map((c) => (
              <div key={c.id} className="cr-comment">
                <div className="small"><b>{c.author}</b> <span className="subtle">{c.createdAt ? new Date(c.createdAt).toLocaleString() : ""}</span>{c.resolved && <span className="chip success">{t("Resolved")}</span>}</div>
                <div className="md-preview" style={{ padding: 0 }} dangerouslySetInnerHTML={{ __html: md(c.body) }} />
              </div>
            ))}
          </div>
        </div>
      ) : (
        <div className="row fill" style={{ alignItems: "stretch" }}>
          <div className="tree" style={{ width: 280, flex: "none", borderRight: "1px solid var(--border)" }}>
            {files.map((f) => (
              <div key={f.path} className={cx("tree-row", current?.path === f.path && "selected")} onClick={() => setFile(f.path)} title={f.oldPath ? `${f.oldPath} → ${f.path}` : f.path}>
                <span className={f.status === "added" ? "vcs-A" : f.status === "deleted" ? "vcs-D" : "vcs-M"}>{f.path.split("/").pop()}</span>
                <span className="subtle small ellipsis grow">{f.path.split("/").slice(0, -1).join("/")}</span>
                <span className="small mono"><span className="vcs-A">+{f.added}</span> <span className="vcs-D">−{f.removed}</span></span>
              </div>
            ))}
          </div>
          <div className="col fill">
            {current ? <DiffLines diff={current.diff} path={current.path} /> : <Empty title={t("No changes")} />}
            {current && comments.filter((c) => c.anchor?.path === current.path).map((c) => (
              <div key={c.id} className="cr-comment" style={{ margin: "0 12px" }}>
                <div className="small"><b>{c.author}</b> · {t("line")} {c.anchor?.newLine ?? c.anchor?.oldLine}</div>
                <div className="small selectable" style={{ whiteSpace: "pre-wrap" }}>{c.body}</div>
              </div>
            ))}
          </div>
        </div>
      )}
      {s.state === "open" && (
        <div className="review-bar">
          <textarea className="field" rows={2} placeholder={t("Comment")} value={body} onChange={(e) => setBody(e.target.value)} />
          <div className="row" style={{ gap: 6 }}>
            <Button small onClick={comment}>{t("Comment")}</Button>
            <Button small onClick={() => review("requestChanges")}>{t("Request Changes")}</Button>
            <Button small onClick={() => review("approve")}>{t("Approve")}</Button>
            <span className="grow" />
            {merge ? (
              <>
                <select className="select" value={merge.method} onChange={(e) => setMerge({ ...merge, method: e.target.value })}>
                  <option value="merge">{t("Merge commit")}</option>
                  <option value="squash">{t("Squash")}</option>
                  <option value="rebase">{t("Rebase")}</option>
                </select>
                <Check on={merge.deleteSourceBranch} label={t("Delete source branch")} onChange={(v) => setMerge({ ...merge, deleteSourceBranch: v })} />
                <Button small onClick={() => setMerge(null)}>{t("Cancel")}</Button>
                <Button small variant="primary" onClick={doMerge}>{t("Confirm Merge")}</Button>
              </>
            ) : (
              <Button small variant="primary" disabled={s.draft} onClick={() => setMerge({ method: "merge", deleteSourceBranch: true })}>{t("Merge…")}</Button>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
