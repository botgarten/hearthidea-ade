// Commands for the active editor from outside it (Search Everywhere).
export type EditorCommand = "rename" | "format" | "blame";
const subs = new Set<(c: EditorCommand) => void>();
export function onEditorCommand(f: (c: EditorCommand) => void) {
  subs.add(f);
  return () => { subs.delete(f); };
}
export const runEditorCommand = (c: EditorCommand) => subs.forEach((f) => f(c));
