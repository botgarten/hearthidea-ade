import { useState } from "react";
import { set, useStore } from "../../lib/store";
import { chooseProject, openProject } from "../../lib/actions";
import { Icon, SearchField, cx } from "../../ui";
import { useT } from "../../lib/i18n";

/** Welcome screen (no project open): IDEA's left nav with Projects list and actions. */
export function Welcome() {
  const t = useT();
  const recent = useStore((s) => s.recent);
  const [q, setQ] = useState("");
  const [sel, setSel] = useState(0);
  const list = recent.filter((r) => !q || r.toLowerCase().includes(q.toLowerCase()));
  return (
    <div className="welcome">
      <aside className="welcome-nav">
        <div className="welcome-brand">
          <img src="/app-icon.png" alt="" width={40} height={40} />
          <div className="col">
            <span style={{ fontWeight: 600, color: "var(--fg-strong)" }}>HearthIDEA ADE</span>
            <span className="small subtle">2.0</span>
          </div>
        </div>
        <div className="tree-row selected"><Icon name="project" /> {t("Projects")}</div>
        <div className="tree-row" onClick={() => set({ settingsOpen: "appearance" })}><Icon name="settings" /> {t("Customize")}</div>
        <div className="tree-row" onClick={() => set({ settingsOpen: "sandbox" })}><Icon name="locked" /> {t("Sandbox")}</div>
      </aside>
      <main className="welcome-main">
        <div className="row" style={{ gap: 8 }}>
          <SearchField value={q} onChange={setQ} placeholder={t("Search projects")} autoFocus
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") { e.preventDefault(); setSel((s) => Math.min(list.length - 1, s + 1)); }
              if (e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(0, s - 1)); }
              if (e.key === "Enter" && list[sel]) openProject(list[sel]);
            }} />
          <span className="grow" />
          <button className="btn" onClick={() => set({ dialog: { kind: "clone" } })}>{t("Clone Repository")}</button>
          <button className="btn primary" onClick={chooseProject}>{t("Open")}</button>
        </div>
        {!recent.length ? (
          <div className="welcome-empty">
            <h2>{t("Welcome to HearthIDEA ADE")}</h2>
            <p className="muted">{t("Open a folder or clone a repository. Agents, terminals and builds run in the nono sandbox.")}</p>
          </div>
        ) : (
          <div className="tree" role="listbox" style={{ padding: 0, marginTop: 8 }}>
            {list.map((r, i) => (
              <div key={r} role="option" aria-selected={i === sel} className={cx("welcome-project", i === sel && "selected")} onMouseEnter={() => setSel(i)} onClick={() => openProject(r)}>
                <span className="avatar">{r.split("/").pop()!.slice(0, 2).toUpperCase()}</span>
                <div className="col grow">
                  <span style={{ fontWeight: 500, color: "var(--fg-strong)" }}>{r.split("/").pop()}</span>
                  <span className="small subtle ellipsis">{r.replace(/^\/Users\/[^/]+/, "~")}</span>
                </div>
                <button className="ib" title={t("Remove from Recent Projects")} onClick={(e) => { e.stopPropagation(); set((s) => ({ recent: s.recent.filter((x) => x !== r) })); }}>
                  <Icon name="close" />
                </button>
              </div>
            ))}
          </div>
        )}
      </main>
    </div>
  );
}
