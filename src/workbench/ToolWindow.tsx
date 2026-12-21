import { useLayoutEffect, useRef, type ReactNode } from "react";
import { IconButton, Tabs, useMenu, type IconName, type MenuItem } from "../ui";
import { hideToolWindow, moveToolWindow, setSplit, sideOf, slotOf, toggleMaximized, toggleStacked } from "../lib/actions";
import { get, useStore, type ToolWindowId } from "../lib/store";
import { isStaged } from "../lib/views";
import { t } from "../lib/i18n";

/**
 * A tool window: 40px header with title, optional content tabs and actions that appear on
 * hover (IDEA's ToolWindowHeader), then the body. Views render this themselves so their
 * tabs and actions live in the header like in IntelliJ.
 */
export function ToolWindow<T extends string>({ id, title, tabs, actions, children }: {
  id: ToolWindowId;
  title: string;
  tabs?: { items: { id: T; label: ReactNode; icon?: IconName; closable?: boolean; badge?: ReactNode }[]; value: T | null; onChange: (id: T) => void; onClose?: (id: T) => void };
  actions?: ReactNode;
  children: ReactNode;
}) {
  const menu = useMenu();
  const staged = useStore((s) => isStaged(s.prefs.view, id));
  const agentsView = useStore((s) => s.prefs.view === "agents");
  const header = useRef<HTMLElement>(null);
  const actionsBox = useRef<HTMLDivElement>(null);
  // The actions float over the tabs: the strip gets that much room at its end (ui.css), so the
  // last tab can be scrolled out from under them.
  useLayoutEffect(() => {
    const box = actionsBox.current!;
    const ro = new ResizeObserver(() => header.current?.style.setProperty("--tw-actions-w", `${box.offsetWidth}px`));
    ro.observe(box);
    return () => ro.disconnect();
  }, []);
  // Built on click: the layout may have changed since this window last rendered.
  const options = (): MenuItem[] => {
  const side = sideOf(id);
  const { open, split } = get().layout;
  const splitShown = !!(open[side] && split[side]);
  return [
    { header: t("Move to") },
    // The left side of the Agents view is the session list.
    ...(agentsView ? [] : [{ label: t("Left"), icon: "chevron-left" as const, run: () => moveToolWindow(id, "left"), disabled: sideOf(id) === "left" }]),
    { label: t("Right"), icon: "chevron-right", run: () => moveToolWindow(id, "right"), disabled: sideOf(id) === "right" },
    { label: t("Bottom"), icon: "chevron-down", run: () => moveToolWindow(id, "bottom"), disabled: sideOf(id) === "bottom" },
    { separator: true },
    slotOf(id) === "split"
      ? { label: t("Show in Main Area"), run: () => setSplit(id, false) }
      : { label: t("Show Split (Next to the Other)"), run: () => setSplit(id, true) },
    ...(splitShown ? [{ label: get().layout.stacked[side] ? t("Show Side by Side") : t("Show Stacked"), run: () => toggleStacked(side) }] : []),
    { separator: true },
    { label: get().layout.maximized ? t("Restore Size") : t("Maximize Tool Window"), shortcut: "⇧⌘.", run: toggleMaximized },
  ];
  };
  return (
    <section className="tw" data-focus-scope tabIndex={-1} aria-label={title}>
      <header ref={header} className={`tw-header${tabs ? " tabbed" : ""}`}>
        <span className="tw-title">{title}</span>
        {tabs && <Tabs items={tabs.items} value={tabs.value} onChange={tabs.onChange} onClose={tabs.onClose} />}
        <div ref={actionsBox} className="tw-actions">
          {actions}
          {!staged && <IconButton icon="more" title={t("Options")} onClick={(e) => menu(e, options())} />}
          {!staged && <IconButton icon="hide" title={t("Hide")} shortcut="⇧⎋" onClick={() => hideToolWindow(id)} />}
        </div>
      </header>
      <div className="tw-body">{children}</div>
    </section>
  );
}
