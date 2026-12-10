/** A path as a literal .gitignore pattern (wildcards, brackets and a trailing space escaped). */
export function literal(path: string): string {
  return path.replace(/[\\*?[]/g, "\\$&").replace(/ $/, "\\ ");
}

export interface IgnoreChoice {
  /** The pattern written to .gitignore. */
  pattern: string;
  kind: "file" | "folder" | "extension";
}

/**
 * What an unversioned file (path relative to the repository root) can be ignored by: the file,
 * its folder, its top-level folder, all files with its extension. Paths are anchored with `/`.
 */
export function ignoreChoices(path: string): IgnoreChoice[] {
  const parts = path.replace(/\/+$/, "").split("/");
  const name = parts[parts.length - 1];
  const out: IgnoreChoice[] = [{ pattern: "/" + literal(parts.join("/")), kind: "file" }];
  if (parts.length > 1) out.push({ pattern: "/" + literal(parts.slice(0, -1).join("/")) + "/", kind: "folder" });
  if (parts.length > 2) out.push({ pattern: "/" + literal(parts[0]) + "/", kind: "folder" });
  const dot = name.lastIndexOf(".");
  if (dot > 0 && dot < name.length - 1) out.push({ pattern: "*" + literal(name.slice(dot)), kind: "extension" });
  return out;
}
