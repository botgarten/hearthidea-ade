import type { SandboxSettings, SettingsImport } from "../../lib/ipc";
import type { Prefs } from "../../lib/store";
import { THEMES } from "../../lib/themes";

const oneOf = (...list: unknown[]) => (v: unknown) => list.includes(v);
const bool = oneOf(true, false);
const between = (min: number, max: number) => (v: unknown) => typeof v === "number" && v >= min && v <= max;

/**
 * Preferences that travel in a shared file: looks and editor behaviour only. Anything that
 * changes what runs where (e.g. terminals without sandbox) stays personal.
 */
const SHAREABLE: Partial<Record<keyof Prefs, (v: unknown) => boolean>> = {
  theme: (v) => v === "system" || THEMES.some((t) => t.id === v),
  uiFontSize: between(11, 16),
  compact: bool,
  smoothScroll: bool,
  editorFont: (v) => typeof v === "string" && /^[A-Za-z0-9 ]{1,40}$/.test(v),
  editorFontSize: between(10, 24),
  editorLineHeight: between(1.2, 2),
  ligatures: bool,
  lineNumbers: bool,
  wordWrap: bool,
  highlightLine: bool,
  showWhitespace: bool,
  tabSize: oneOf(2, 3, 4, 8),
  autoSave: bool,
  terminalFontSize: between(10, 18),
  terminalCursorBlink: bool,
  terminalScrollback: between(1000, 100000),
};

export function sharedPrefs(prefs: object): Partial<Prefs> {
  const values = prefs as Record<string, unknown>;
  return Object.fromEntries(Object.entries(SHAREABLE).filter(([k, ok]) => k in values && ok!(values[k])).map(([k]) => [k, values[k]]));
}

/** Adds the chosen entries; a folder that was read-only becomes writable if the import says so. */
export function mergeImport(current: SandboxSettings, add: Pick<SettingsImport, "domains" | "ports" | "folders">): SandboxSettings {
  return {
    ...current,
    domains: [...new Set([...current.domains, ...add.domains])],
    ports: [...new Set([...current.ports, ...add.ports])],
    folders: [...current.folders.filter((f) => !add.folders.some((a) => a.path === f.path)), ...add.folders],
  };
}
