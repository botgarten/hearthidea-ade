import { api } from "../../lib/ipc";
import { attempt, showToolWindow } from "../../lib/actions";
import { get, set } from "../../lib/store";

let counter = 0;

/** Find Usages (⌥F7): results open as a tab in the Find tool window. */
export async function findUsagesOf(text: string, sourcePath?: string, allFiles = false, importsOnly = false) {
  const root = get().project?.root;
  if (!root || !text) return;
  const id = `u${++counter}`;
  set((s) => ({ find: [...s.find.slice(-7), { id, title: `Usages of ${text}`, kind: "usages" }], activeFind: id }));
  showToolWindow("find");
  const usages = await attempt(() => api.findUsages(root, { text, allFiles, importsOnly, sourcePath }), "Find Usages failed");
  set((s) => ({ find: s.find.map((f) => (f.id === id ? { ...f, usages: usages ?? { usages: [], scannedFiles: 0, truncated: false } } : f)) }));
}

export async function findInFiles(query: { text: string; caseSensitive: boolean; wholeWords: boolean; regex: boolean; mask?: string }) {
  const root = get().project?.root;
  if (!root || !query.text) return;
  const id = `t${++counter}`;
  set((s) => ({ find: [...s.find.slice(-7), { id, title: `“${query.text}”`, kind: "text" }], activeFind: id }));
  showToolWindow("find");
  const hits = await attempt(() => api.searchText(root, query), "Find in Files failed");
  set((s) => ({ find: s.find.map((f) => (f.id === id ? { ...f, hits: hits ?? [] } : f)) }));
}
