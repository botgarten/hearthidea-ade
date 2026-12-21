import { api } from "../../lib/ipc";
import { set } from "../../lib/store";
import { updatedFrom } from "./notes";

const KEY = "hearth2:seenVersion";

/** Opens the release notes; `from`: only what is newer than that version. */
export function openWhatsNew(from: string | null = null) {
  set({ settingsOpen: null, dialog: { kind: "whatsNew", data: { from } } });
}

/** On start: shows the release notes once after an update. */
export async function showAfterUpdate() {
  // Read before anything is stored: tells an update from a first install.
  const usedBefore = ["recent", "prefs", "layout2"].some((k) => localStorage.getItem(`hearth2:${k}`));
  const { version } = await api.appInfo();
  const from = updatedFrom(localStorage.getItem(KEY), version, usedBefore);
  localStorage.setItem(KEY, version);
  if (from) openWhatsNew(from);
}
