// Theme registry: a base (Islands light/dark tokens) plus an optional color scheme on top.
export type ThemeId = "light" | "dark" | "storm" | "solarized-dark" | "solarized-light" | "system";

export interface ThemeInfo {
  id: Exclude<ThemeId, "system">;
  name: string;
  dark: boolean;
  /** Swatch colors for the theme picker: frame, island, accent, text, keyword, string. */
  swatch: [string, string, string, string, string, string];
}

export const THEMES: ThemeInfo[] = [
  { id: "light", name: "Islands Light", dark: false, swatch: ["#f7f8fa", "#ffffff", "#3574f0", "#1e1f22", "#0033b3", "#067d17"] },
  { id: "dark", name: "Islands Dark", dark: true, swatch: ["#26282c", "#191a1c", "#3871e1", "#dfe1e5", "#cf8e6d", "#6aab73"] },
  { id: "storm", name: "Storm", dark: true, swatch: ["#1b1e2d", "#24283b", "#7aa2f7", "#c0caf5", "#bb9af7", "#9ece6a"] },
  { id: "solarized-dark", name: "Solarized Dark", dark: true, swatch: ["#00212b", "#002b36", "#268bd2", "#93a1a1", "#859900", "#2aa198"] },
  { id: "solarized-light", name: "Solarized Light", dark: false, swatch: ["#eee8d5", "#fdf6e3", "#268bd2", "#586e75", "#859900", "#2aa198"] },
];

/** The concrete theme for a preference ("system" follows macOS light/dark). */
export function resolveTheme(pref: ThemeId): ThemeInfo {
  if (pref === "system") return THEMES[matchMedia("(prefers-color-scheme: dark)").matches ? 1 : 0];
  return THEMES.find((t) => t.id === pref) ?? THEMES[0];
}

export function applyTheme(pref: ThemeId): ThemeInfo {
  const th = resolveTheme(pref);
  const root = document.documentElement;
  root.dataset.theme = th.dark ? "dark" : "light";
  if (th.id === "light" || th.id === "dark") delete root.dataset.scheme;
  else root.dataset.scheme = th.id;
  return th;
}
