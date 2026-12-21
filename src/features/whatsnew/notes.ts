// Release notes from CHANGELOG.md: parsing and which of them are new after an update.

export interface Release { /** null: not released yet (development builds). */ version: string | null; date?: string; body: string }

/** Last version without the Agents view and without this dialog: the start for anyone updating without a remembered version. */
export const BEFORE_TRACKING = "2.11.1";

export function parseChangelog(md: string): Release[] {
  return md.split(/^## /m).slice(1).map((part) => {
    const nl = part.indexOf("\n");
    const [head, date] = (nl < 0 ? part : part.slice(0, nl)).split("·").map((s) => s.trim());
    return { version: /^\d/.test(head) ? head : null, date, body: nl < 0 ? "" : part.slice(nl + 1).trim() };
  });
}

/** Orders versions; a pre-release (2.0.0-alpha.1) comes before its release. */
export function compareVersions(a: string, b: string): number {
  const parse = (v: string) => { const [core, pre] = v.split("-", 2); return { core: core.split(".").map(Number), pre }; };
  const x = parse(a), y = parse(b);
  for (let i = 0; i < 3; i++) if ((x.core[i] ?? 0) !== (y.core[i] ?? 0)) return (x.core[i] ?? 0) - (y.core[i] ?? 0);
  if (x.pre === y.pre) return 0;
  return !x.pre ? 1 : !y.pre ? -1 : x.pre.localeCompare(y.pre, "en", { numeric: true });
}

/** Releases newer than `from`; without `from` (opened by hand) the latest three. */
export function notesSince(releases: Release[], from: string | null): Release[] {
  return from ? releases.filter((r) => !r.version || compareVersions(r.version, from) > 0) : releases.slice(0, 3);
}

/** Whether these notes contain the release that brought the Agents view (the first one after 2.11.1). */
export function introducesAgentsView(shown: Release[], all: Release[]): boolean {
  const newer = all.filter((r) => !r.version || compareVersions(r.version, BEFORE_TRACKING) > 0);
  return newer.length > 0 && shown.includes(newer[newer.length - 1]);
}

/** Which version to show the notes from after starting `current`; null shows nothing. */
export function updatedFrom(seen: string | null, current: string, usedBefore: boolean): string | null {
  const from = seen ?? (usedBefore ? BEFORE_TRACKING : null);
  return from && compareVersions(current, from) > 0 ? from : null;
}
