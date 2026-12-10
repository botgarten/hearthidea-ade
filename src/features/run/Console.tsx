import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api } from "../../lib/ipc";
import { onBuildOutput, openFile } from "../../lib/actions";
import { cx } from "../../ui";

const MAX = 1_500_000;
const FILE_REF = /((?:[\w.-]+\/)+[\w.-]+\.(?:java|kt|ts|tsx|js|jsx|go|rs|py|rb|swift|php|cs|scala|vue|svelte|c|cpp|h)):(\d+)(?::(\d+))?/;

function classify(line: string): string | undefined {
  if (/\b(ERROR|FAILURE|FAILED|Exception|panicked|error(\[E\d+\])?:)/.test(line)) return "err";
  if (/\b(WARN(ING)?|warning:)/.test(line)) return "warn";
  if (/\b(BUILD SUCCESS|Started \w+ in|ready in|Compiled successfully|Finished)\b/.test(line)) return "ok";
  return undefined;
}

function Line({ text }: { text: string }) {
  const m = text.match(FILE_REF);
  const cls = classify(text);
  if (!m || m.index === undefined) return <div className={cls}>{text || " "}</div>;
  return (
    <div className={cls}>
      {text.slice(0, m.index)}
      <a onClick={() => openFile(m[1].replace(/^.*?(src\/|crates\/|app\/|lib\/)/, "$1"), Number(m[2]), m[3] ? Number(m[3]) - 1 : 0)}>{m[0]}</a>
      {text.slice(m.index + m[0].length)}
    </div>
  );
}

/** Build/service output: follows the end unless the user scrolled up (IDEA's console). */
export function Console({ runId, wrap, follow, clearTick }: { runId: string; wrap: boolean; follow: boolean; clearTick: number }) {
  const [text, setText] = useState("");
  useEffect(() => {
    let alive = true;
    setText("");
    api.buildOutput(runId).then((t) => alive && setText(t)).catch(() => {});
    const off = onBuildOutput(runId, (chunk) => setText((t) => (t.length + chunk.length > MAX ? (t + chunk).slice(-MAX * 0.8) : t + chunk)));
    return () => {
      alive = false;
      off();
    };
  }, [runId]);
  useEffect(() => setText(""), [clearTick]);
  return <LogText text={text} wrap={wrap} follow={follow} />;
}

/** Read-only log text that follows the end unless the user scrolled up. */
export function LogText({ text, wrap, follow }: { text: string; wrap: boolean; follow: boolean }) {
  const ref = useRef<HTMLPreElement>(null);
  const stick = useRef(true);
  useLayoutEffect(() => {
    const el = ref.current;
    if (el && (stick.current || follow)) el.scrollTop = el.scrollHeight;
  }, [text, follow]);
  const lines = text.split("\n");
  return (
    <pre
      ref={ref}
      role="log"
      className={cx("console", wrap && "wrap")}
      onScroll={(e) => {
        const el = e.currentTarget;
        stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
      }}
    >
      {lines.length > 4000 && <div className="sys">… {lines.length - 4000} earlier lines</div>}
      {lines.slice(-4000).map((l, i) => (
        <Line key={i} text={l} />
      ))}
    </pre>
  );
}
