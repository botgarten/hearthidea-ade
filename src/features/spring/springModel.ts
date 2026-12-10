import { api } from "../../lib/ipc";
import { notify, openFile } from "../../lib/actions";
import { t } from "../../lib/i18n";

/** `com.demo.shop.CheckoutService` → `CheckoutService` (generics and proxies dropped). */
export const shortType = (type: string) => clean(type).split(".").pop() ?? type;

/** Drops CGLIB/ByteBuddy proxy suffixes: `Foo$$SpringCGLIB$$0` → `Foo`. */
const clean = (type: string) => type.replace(/\$\$.*$/, "").replace(/<.*$/, "");

/** `file [/…/target/classes/com/demo/Foo.class]` or `class path resource [com/demo/Config.class]` → `com.demo.Foo`. */
export function resourceClass(resource?: string | null): string | undefined {
  const m = resource?.match(/\[(.+?)\.class\]$/);
  if (!m) return undefined;
  const path = m[1].replace(/\\/g, "/");
  const rel = path.match(/\/(?:target\/(?:test-)?classes|build\/classes\/(?:java|kotlin)\/(?:main|test)|out\/production\/[^/]+|bin\/main)\/(.+)$/)?.[1] ?? (/^[\w$]+(\/[\w$]+)*$/.test(path) ? path : undefined);
  return rel?.replace(/\//g, ".");
}

/** The classes a bean stands for: its type and the class that defines it (for @Bean methods). */
export function classesOf(type?: string, resource?: string | null): string[] {
  const out: string[] = [];
  const ty = type && !/^(jdk\.proxy\d*|com\.sun\.proxy)\./.test(type) ? clean(type) : undefined;
  if (ty) out.push(ty);
  const rc = resourceClass(resource);
  if (rc && rc !== ty) out.push(rc);
  return out;
}

/**
 * The project's own packages: those of classes loaded from the build output folders
 * (`target/classes`, `build/classes` …), cut to three segments (`com.demo.shop`).
 */
export function ownPackages(beans: { resource?: string | null }[], _root: string): string[] {
  const set = new Set<string>();
  for (const b of beans) {
    if (!b.resource?.startsWith("file [")) continue;
    const c = resourceClass(b.resource);
    if (!c) continue;
    const segs = c.split(".").slice(0, -1);
    if (segs.length) set.add(segs.slice(0, 3).join("."));
  }
  // Keep only the shortest prefixes (com.demo.shop covers com.demo.shop.web).
  const all = [...set].sort((a, b) => a.length - b.length);
  return all.filter((p, i) => !all.slice(0, i).some((q) => p === q || p.startsWith(`${q}.`)));
}

/** Line (1-based) of a method declaration named `name`, skipping calls (`x.name(`, `return name(`). */
export function methodLine(text: string, name: string): number | undefined {
  const re = new RegExp(`(^|[\\s>])${name.replace(/[$]/g, "\\$")}\\s*\\(`);
  const lines = text.split("\n");
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i];
    const m = re.exec(l);
    if (!m) continue;
    const before = l.slice(0, m.index + m[1].length).trim();
    if (!before || /[=.(]|\breturn\b|\bnew\b/.test(before)) continue;
    return i + 1;
  }
  return undefined;
}

/** Opens a class's source (Java or Kotlin) in the project, at `method` if given. */
export async function openClass(root: string, className: string, method?: string) {
  const outer = className.replace(/\$.*$/, "");
  const name = outer.split(".").pop()!;
  const pkgPath = outer.split(".").slice(0, -1).join("/");
  const hits = await api.searchEverywhere(root, name, "files").catch(() => []);
  const files = hits.map((h) => h.path).filter((p) => p.endsWith(`/${name}.java`) || p.endsWith(`/${name}.kt`) || p === `${name}.java`);
  const path = files.find((p) => p.includes(`${pkgPath}/${name}.`)) ?? files[0];
  if (!path) {
    notify("info", t("Source not in this project"), outer);
    return;
  }
  let line: number | undefined;
  if (method) {
    const c = await api.read(root, path).catch(() => null);
    if (c?.text) line = methodLine(c.text, method);
  }
  openFile(path, line);
}
