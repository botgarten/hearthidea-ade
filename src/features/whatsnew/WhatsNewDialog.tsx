import { useMemo } from "react";
import { marked } from "marked";
import DOMPurify from "dompurify";
import { openUrl } from "@tauri-apps/plugin-opener";
import german from "../../../CHANGELOG.md?raw";
import english from "../../../CHANGELOG.en.md?raw";
import { set, useStore } from "../../lib/store";
import { Button, Dialog } from "../../ui";
import { useT } from "../../lib/i18n";
import { introducesAgentsView, notesSince, parseChangelog } from "./notes";
import { ViewCards } from "./ViewCards";

const close = () => set({ dialog: null });
const html = (md: string) => DOMPurify.sanitize(marked.parse(md, { async: false }) as string);

/** Release notes since the last used version, with an introduction to the Agents view when it is new. */
export default function WhatsNewDialog({ data }: { data?: { from: string | null } }) {
  const t = useT();
  const lang = useStore((s) => s.prefs.lang);
  const { shown, intro } = useMemo(() => {
    const all = parseChangelog(german);
    const translated = lang === "en" ? parseChangelog(english) : [];
    const list = notesSince(all, data?.from ?? null);
    return {
      intro: introducesAgentsView(list, all),
      shown: list.map((r) => ({ ...r, html: html(translated.find((e) => e.version === r.version)?.body ?? r.body) })),
    };
  }, [lang, data?.from]);
  // Links open in the browser, not in the app's own window.
  const click = (e: React.MouseEvent) => {
    const a = (e.target as HTMLElement).closest("a");
    if (!a) return;
    e.preventDefault();
    if (/^https?:/.test(a.href)) openUrl(a.href).catch(() => {});
  };
  return (
    <Dialog title={t("What's New in HIDE")} onClose={close} width={680} className="whats-new"
      footer={<Button variant="primary" autoFocus onClick={close}>{t("Got It")}</Button>}>
      {intro && (
        <section className="wn-intro">
          <h2>{t("The agent moves to the centre")}</h2>
          <p>{t("HIDE now opens in the Agents view. You talk to the agent in the middle; what it needs from you is on the left, the code it changes on the right. Everything from the classic view is still there.")}</p>
          <ViewCards large />
          <p className="wn-hint">{t("Pick the view you like. You can switch any time with the window icon in the title bar or ⌥⌘A.")}</p>
        </section>
      )}
      <div className="wn-notes selectable" onClick={click}>
        {shown.map((r) => (
          <section key={r.version ?? "next"}>
            <h3>{r.version ? `${t("Version")} ${r.version}` : t("Coming next")}{r.date && <span className="subtle">{new Date(`${r.date}T12:00`).toLocaleDateString(lang, { dateStyle: "long" })}</span>}</h3>
            <div dangerouslySetInnerHTML={{ __html: r.html }} />
          </section>
        ))}
      </div>
    </Dialog>
  );
}
