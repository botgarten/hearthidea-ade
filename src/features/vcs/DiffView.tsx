import { useEffect, useState } from "react";
import { api } from "../../lib/ipc";
import { useStore } from "../../lib/store";
import { attempt, openFile, refreshGit } from "../../lib/actions";
import { Empty, IconButton } from "../../ui";
import { t } from "../../lib/i18n";

interface Line { kind: "add" | "del" | "ctx" | "hunk" | "meta"; text: string; old?: number; neu?: number }

export function parseDiff(diff: string): Line[] {
  const out: Line[] = [];
  let o = 0, n = 0;
  for (const raw of diff.split("\n")) {
    if (raw.startsWith("@@")) {
      const m = raw.match(/@@ -(\d+)(?:,\d+)? \+(\d+)/);
      if (m) { o = Number(m[1]); n = Number(m[2]); }
      out.push({ kind: "hunk", text: raw });
    } else if (/^(diff |index |--- |\+\+\+ |new file|deleted file|similarity|rename |old mode|new mode|commit |Author:|Date:|Merge:)/.test(raw)) {
      out.push({ kind: "meta", text: raw });
    } else if (raw.startsWith("+")) out.push({ kind: "add", text: raw.slice(1), neu: n++ });
    else if (raw.startsWith("-")) out.push({ kind: "del", text: raw.slice(1), old: o++ });
    else if (raw.startsWith("\\")) out.push({ kind: "meta", text: raw });
    else out.push({ kind: "ctx", text: raw.startsWith(" ") ? raw.slice(1) : raw, old: o++, neu: n++ });
  }
  return out;
}

export function DiffLines({ diff }: { diff: string }) {
  const lines = parseDiff(diff);
  if (!diff.trim()) return <Empty title={t("No changes")} />;
  return (
    <div className="diff">
      {lines.map((l, i) => (
        <div key={i} className={`dl ${l.kind}`}>
          <span className="n">{l.old ?? ""}</span>
          <span className="n">{l.neu ?? ""}</span>
          <span className="t">{l.kind === "add" ? "+ " : l.kind === "del" ? "- " : "  "}{l.text}</span>
        </div>
      ))}
    </div>
  );
}

export function DiffView({ path, staged, untracked, text }: { path: string; staged: boolean; untracked: boolean; text?: string }) {
  const root = useStore((s) => s.project?.root ?? "");
  const tick = useStore((s) => s.git);
  const [diff, setDiff] = useState<string | null>(text ?? null);
  useEffect(() => {
    if (text !== undefined) return setDiff(text);
    api.gitDiff(root, path, untracked, staged).then(setDiff, () => setDiff(""));
  }, [root, path, staged, untracked, text, tick]);
  return (
    <div className="editor-body">
      {path && (
        <div className="toolbar" style={{ borderBottom: "1px solid var(--border)" }}>
          {staged ? (
            <IconButton icon="remove" title={t("Unstage")} onClick={() => attempt(() => api.gitUnstage(root, [path])).then(refreshGit)} />
          ) : (
            <IconButton icon="add" title={t("Stage")} onClick={() => attempt(() => api.gitStage(root, [path])).then(refreshGit)} />
          )}
          <IconButton icon="edit" title={t("Jump to Source")} shortcut="F4" onClick={() => openFile(path)} />
          <span className="sep" />
          <span className="muted small ellipsis">{path} · {staged ? t("Staged") : t("Local changes")}</span>
        </div>
      )}
      {diff === null ? <div className="fill" /> : <DiffLines diff={diff} />}
    </div>
  );
}
