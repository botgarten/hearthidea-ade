import { useSyncExternalStore } from "react";
import { ToolWindow } from "../../workbench/ToolWindow";
import { Empty, Icon, IconButton } from "../../ui";
import { history } from "../../lib/actions";
import { useT } from "../../lib/i18n";

/** Notifications tool window: every balloon of this session, newest first. */
export default function NotificationsView() {
  const t = useT();
  const items = useSyncExternalStore(history.subscribe, history.list);
  return (
    <ToolWindow id="notifications" title={t("Notifications")} actions={<IconButton icon="delete" title={t("Clear All")} onClick={history.clear} />}>
      {!items.length ? <Empty title={t("No notifications")} /> : (
        <div className="tree" style={{ paddingTop: 4 }}>
          {[...items].reverse().map((b) => (
            <div key={b.id} className="notification">
              <Icon name={b.kind === "error" ? "error" : b.kind === "warning" ? "warning" : b.kind === "success" ? "success" : "info"} />
              <div className="col grow">
                <span style={{ fontWeight: 500 }}>{b.title}</span>
                {b.body && <span className="small muted selectable" style={{ whiteSpace: "pre-wrap" }}>{b.body}</span>}
                <span className="small subtle">{new Date(b.time).toLocaleTimeString()}</span>
                {b.action && <button className="link small" style={{ alignSelf: "flex-start" }} onClick={b.action.run}>{b.action.label}</button>}
              </div>
            </div>
          ))}
        </div>
      )}
    </ToolWindow>
  );
}
