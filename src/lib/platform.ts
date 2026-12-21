// The look is the same on every platform; only what the OS dictates differs: shortcut labels
// (⌘ on macOS, Ctrl+ elsewhere) and the window buttons (traffic lights vs. Windows controls).

const platform = typeof navigator === "undefined" ? "" : navigator.platform.toLowerCase();

export const isMac = platform.includes("mac");
export const isWindows = platform.includes("win");

const NAMES: Record<string, string> = {
  "⌘": "Ctrl", "⌃": "Ctrl", "⌥": "Alt", "⇧": "Shift", "⇥": "Tab", "↩": "Enter", "⏎": "Enter",
  "⌫": "Backspace", "⌦": "Delete", "⎋": "Esc", "↑": "Up", "↓": "Down", "←": "Left", "→": "Right",
};

/** A shortcut as macOS writes it (`⌘⇧E`, `⌃⇥`, `⇧⇧`) in this platform's notation (`Ctrl+Shift+E`). */
export function kbd(shortcut: string, mac = isMac): string {
  if (mac || !shortcut) return shortcut;
  if (shortcut === "⇧⇧") return "Double Shift";
  return shortcut
    .split(" ")
    .map((chord) => {
      const parts: string[] = [];
      let rest = "";
      for (const ch of chord) {
        if (NAMES[ch] && !rest) parts.push(NAMES[ch]);
        else rest += ch;
      }
      // ⌘ and ⌃ both become Ctrl: say it once.
      const keys = parts.filter((p, i) => parts.indexOf(p) === i);
      if (rest) keys.push(rest.length === 1 ? rest.toUpperCase() : rest);
      return keys.join("+");
    })
    .join(" ");
}
