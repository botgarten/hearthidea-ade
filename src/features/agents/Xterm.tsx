import { useEffect, useRef } from "react";
import { Terminal, type ITheme } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api } from "../../lib/ipc";
import { onOutput } from "../../lib/actions";
import { get, useStore } from "../../lib/store";

/** A web link from the terminal, in the default browser (only http/https). */
function openLink(uri: string) {
  if (/^https?:\/\//i.test(uri)) openUrl(uri).catch(() => {});
}

function b64ToBytes(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

function theme(): ITheme {
  const cs = getComputedStyle(document.documentElement);
  const v = (n: string, f = "") => cs.getPropertyValue(n).trim() || f;
  const a = (n: string) => v(`--terminal-ansi-${n}`, v(`--ansi-${n}`));
  return {
    background: v("--bg-island"),
    foreground: v("--fg"),
    cursor: v("--fg-strong"),
    cursorAccent: v("--bg-island"),
    selectionBackground: v("--bg-editor-selection"),
    black: a("black"), red: a("red"), green: a("green"), yellow: a("yellow"), blue: a("blue"), magenta: a("magenta"), cyan: a("cyan"), white: a("white"),
    brightBlack: a("bright-black"), brightRed: a("bright-red"), brightGreen: a("bright-green"), brightYellow: a("bright-yellow"),
    brightBlue: a("bright-blue"), brightMagenta: a("bright-magenta"), brightCyan: a("bright-cyan"), brightWhite: a("bright-white"),
  };
}

/** A PTY-backed terminal (agent session or shell) rendered with xterm.js. */
export function Xterm({ id, active = true }: { id: string; active?: boolean }) {
  const host = useRef<HTMLDivElement>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const themeName = useStore((s) => s.prefs.theme);
  const compact = useStore((s) => s.prefs.compact);
  const termFont = useStore((s) => s.prefs.terminalFontSize);
  const blink = useStore((s) => s.prefs.terminalCursorBlink);
  const scrollback = useStore((s) => s.prefs.terminalScrollback);
  useEffect(() => {
    const term = termRef.current;
    if (!term) return;
    term.options.fontSize = termFont;
    term.options.cursorBlink = blink;
    term.options.scrollback = scrollback;
    try {
      fitRef.current?.fit();
      api.agentResize(id, term.cols, term.rows).catch(() => {});
    } catch {
      /* hidden */
    }
  }, [termFont, blink, scrollback, id]);

  useEffect(() => {
    const cs = getComputedStyle(document.documentElement);
    const term = new Terminal({
      fontFamily: cs.getPropertyValue("--font-mono").trim() || "JetBrains Mono, Menlo, monospace",
      fontSize: get().prefs.terminalFontSize,
      lineHeight: 1.2,
      cursorBlink: get().prefs.terminalCursorBlink,
      allowProposedApi: true,
      scrollback: get().prefs.terminalScrollback,
      macOptionIsMeta: true,
      theme: theme(),
      // Hyperlinks the program marks itself (OSC 8, e.g. Claude Code's login link) open in the
      // browser like plain-text URLs. xterm's default asks with confirm() and then calls
      // window.open, which the app's web view ignores.
      linkHandler: { activate: (_e, uri) => openLink(uri), allowNonHttpProtocols: false },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.loadAddon(new WebLinksAddon((_e, uri) => openLink(uri)));
    term.open(host.current!);
    termRef.current = term;
    fitRef.current = fit;
    let ready = false;
    const queue: string[] = [];
    api.agentScrollback(id)
      .then((b64) => {
        if (b64) term.write(b64ToBytes(b64));
      })
      .catch(() => {})
      .finally(() => {
        ready = true;
        queue.splice(0).forEach((q) => term.write(b64ToBytes(q)));
      });
    const off = onOutput(id, (b64) => (ready ? term.write(b64ToBytes(b64)) : queue.push(b64)));
    const sub = term.onData((d) => api.agentWrite(id, d).catch(() => {}));
    // Binary (mouse reports): a latin-1 string, sent as base64 bytes.
    const bin = term.onBinary((d) => api.agentWrite(id, btoa(d), true).catch(() => {}));
    const resize = () => {
      if (!host.current || host.current.offsetWidth < 20 || host.current.offsetHeight < 20) return;
      try {
        fit.fit();
        api.agentResize(id, term.cols, term.rows).catch(() => {});
      } catch {
        /* not visible */
      }
    };
    const ro = new ResizeObserver(() => requestAnimationFrame(resize));
    ro.observe(host.current!);
    resize();
    return () => {
      off();
      sub.dispose();
      bin.dispose();
      ro.disconnect();
      term.dispose();
      termRef.current = null;
    };
  }, [id]);

  useEffect(() => {
    const term = termRef.current;
    if (!term) return;
    requestAnimationFrame(() => {
      term.options.theme = theme();
    });
  }, [themeName, compact]);

  useEffect(() => {
    if (active) {
      requestAnimationFrame(() => {
        try {
          fitRef.current?.fit();
        } catch {
          /* hidden */
        }
        termRef.current?.focus();
      });
    }
  }, [active]);

  return <div ref={host} className="term-host" />;
}
