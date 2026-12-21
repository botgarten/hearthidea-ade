import { kbd } from "../../lib/platform";
import { useEffect, useMemo, useState } from "react";
import type { RunView } from "../../lib/ipc";
import { get, useStore } from "../../lib/store";
import { openAgentTab } from "../../lib/actions";
import { Icon, agentIcon, cx, usePopup } from "../../ui";
import { dotClass, statusLabel, turnTime } from "./status";
import { useT } from "../../lib/i18n";

let opener: ((r: DOMRect | null) => void) | null = null;
/** Opens the session switcher (anchored to a rect, or centered). */
export function openSwitcher(anchor: DOMRect | null = null) {
  opener?.(anchor);
}

const ORDER: Record<string, number> = { needsInput: 0, blocked: 0, running: 1, done: 2, idle: 3, inactive: 4 };

/** Sorted sessions of all workspaces: attention first, then running, done, idle, ended. */
export function useAllSessions(): RunView[] {
  const runs = useStore((s) => s.runs.filter((r) => r.purpose === "session"));
  return useMemo(() => [...runs].sort((a, b) => (ORDER[a.isRunning ? a.status : "inactive"] - ORDER[b.isRunning ? b.status : "inactive"]) || b.updated - a.updated), [runs]);
}

function SwitcherList({ close }: { close: () => void }) {
  const t = useT();
  const sessions = useAllSessions();
  const root = useStore((s) => s.project?.root);
  const selected = useStore((s) => s.selectedRun);
  const [q, setQ] = useState("");
  const [now, setNow] = useState(Date.now());
  useEffect(() => { const i = setInterval(() => setNow(Date.now()), 1000); return () => clearInterval(i); }, []);
  const list = sessions.filter((r) => !q || `${r.title} ${r.kindName} ${r.folderName}`.toLowerCase().includes(q.toLowerCase()));
  const [active, setActive] = useState(() => Math.max(0, list.findIndex((r) => r.id !== selected)));
  const groups = [...new Set(list.map((r) => r.directory))].sort((a, b) => (a === root ? -1 : b === root ? 1 : 0));
  const pick = (r: RunView) => { close(); openAgentTab(r); };
  return (
    <div className="switcher" onKeyDown={(e) => {
      if (e.key === "ArrowDown" || (e.key === "Tab" && !e.shiftKey)) { e.preventDefault(); setActive((a) => (a + 1) % Math.max(1, list.length)); }
      if (e.key === "ArrowUp" || (e.key === "Tab" && e.shiftKey)) { e.preventDefault(); setActive((a) => (a - 1 + list.length) % Math.max(1, list.length)); }
      if (e.key === "Enter" && list[active]) { e.preventDefault(); pick(list[active]); }
    }}>
      <div className="switcher-head">
        <span className="switcher-title">{t("Sessions")}</span>
        <span className="subtle small">{sessions.filter((r) => r.isRunning).length} {t("running")} · {sessions.filter((r) => r.status === "needsInput" || r.status === "blocked").length} {t("need input")}</span>
      </div>
      <div className="search-field" style={{ margin: "0 10px 6px" }}>
        <Icon name="search" />
        <input autoFocus value={q} onChange={(e) => { setQ(e.target.value); setActive(0); }} placeholder={t("Filter sessions and workspaces")} />
      </div>
      <div className="switcher-list" role="listbox">
        {!list.length && <div className="menu-header" style={{ padding: 12 }}>{t("No agent sessions yet.")}</div>}
        {groups.map((dir) => (
          <div key={dir}>
            <div className="switcher-group">
              <Icon name="folder" size={14} />
              <span>{dir.split("/").pop()}</span>
              {dir === root && <span className="chip" style={{ height: 16 }}>{t("current")}</span>}
              <span className="subtle ellipsis">{dir.replace(/^\/Users\/[^/]+/, "~")}</span>
            </div>
            {list.filter((r) => r.directory === dir).map((r) => {
              const i = list.indexOf(r);
              return (
                <div key={r.id} role="option" aria-selected={i === active} className={cx("switcher-row", i === active && "active", r.id === selected && "current")}
                  onMouseMove={() => i !== active && setActive(i)} onClick={() => pick(r)}>
                  <Icon name={agentIcon(r.kind)} size={18} />
                  <div className="col grow">
                    <span className="ellipsis sw-title">{r.title || r.kindName}</span>
                    {r.detail && <span className="ellipsis small subtle">{r.detail}</span>}
                  </div>
                  <span className={cx("sw-status", dotClass(r))}>
                    <span className={`dot ${dotClass(r)}`} />
                    {r.isRunning ? statusLabel(r.status) : t("Ended")}
                  </span>
                  <span className="subtle small sw-time">{turnTime(r, now)}</span>
                  {!r.sandboxed && <Icon name="warning" size={14} title={t("No sandbox")} />}
                </div>
              );
            })}
          </div>
        ))}
      </div>
      <div className="switcher-foot subtle small">↑↓ / ⇥ {t("select")} · ⏎ {t("open")} · {t("switches the workspace if needed")}</div>
    </div>
  );
}

/** Mounts the switcher popup host (once, in the workbench) and ⌃⇥ / ⌘⇧E shortcuts. */
export function SessionSwitcherHost() {
  const { open } = usePopup();
  useEffect(() => {
    opener = (anchor) => {
      const w = 620;
      const x = anchor ? Math.min(anchor.left, window.innerWidth - w - 12) : (window.innerWidth - w) / 2;
      const y = anchor ? anchor.bottom + 4 : 80;
      open({ x, y, minWidth: w, content: (close) => <SwitcherList close={close} /> });
    };
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey && e.key === "Tab") || ((e.metaKey || e.ctrlKey) && e.shiftKey && e.key.toLowerCase() === "e")) {
        if (!get().runs.length) return;
        e.preventDefault();
        opener?.(null);
      }
    };
    window.addEventListener("keydown", key);
    return () => { window.removeEventListener("keydown", key); opener = null; };
  }, [open]);
  return null;
}

/** Title bar widget: status summary of all sessions, opens the switcher. */
export function SessionsWidget() {
  const t = useT();
  const sessions = useAllSessions();
  const running = sessions.filter((r) => r.isRunning);
  const attention = running.filter((r) => r.status === "needsInput" || r.status === "blocked").length;
  const busy = running.filter((r) => r.status === "running").length;
  const done = running.filter((r) => r.status === "done").length;
  return (
    <button className="widget sessions-widget" title={`${t("Sessions")} (${kbd("⌃⇥")})`} onClick={(e) => openSwitcher((e.currentTarget as HTMLElement).getBoundingClientRect())}>
      <Icon name="agents" />
      <span className="w-text">{t("Sessions")}</span>
      {attention > 0 && <span className="sw-count warn" title={t("Needs input")}>{attention}</span>}
      {busy > 0 && <span className="sw-count run" title={t("Running")}>{busy}</span>}
      {done > 0 && <span className="sw-count done" title={t("Done")}>{done}</span>}
      {!running.length && <span className="subtle small">0</span>}
      <Icon name="chevron-down" className="chev" />
    </button>
  );
}
