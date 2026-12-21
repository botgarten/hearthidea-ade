import { useStore } from "../../lib/store";
import { setView } from "../../lib/actions";
import { cx } from "../../ui";
import { useT } from "../../lib/i18n";

/** Choice between the two workbench views, each with a small labelled sketch. */
export function ViewCards({ large }: { large?: boolean }) {
  const t = useT();
  const view = useStore((s) => s.prefs.view);
  const parts = { agents: ["Specs & Sessions", "Agent", "Files & Editor"], classic: ["Project", "Editor", "Agent"] };
  return (
    <div className={cx("view-cards", large && "large")} role="radiogroup" aria-label={t("View")}>
      {(["agents", "classic"] as const).map((v) => (
        <button key={v} role="radio" aria-checked={view === v} className={cx("view-card", view === v && "selected")} onClick={() => setView(v)}>
          <span className={`view-sketch ${v}`} aria-hidden>{parts[v].map((p) => <i key={p}>{large && t(p)}</i>)}</span>
          <span className="view-name">{v === "agents" ? t("Agents View") : t("Classic View")}</span>
          <span className="set-hint">{v === "agents" ? t("The agent in the centre, files and editor on the right.") : t("The IntelliJ layout with the editor in the centre.")}</span>
        </button>
      ))}
    </div>
  );
}
