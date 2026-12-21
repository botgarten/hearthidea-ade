import { describe, expect, it } from "vitest";
import german from "../../../CHANGELOG.md?raw";
import english from "../../../CHANGELOG.en.md?raw";
import { compareVersions, introducesAgentsView, notesSince, parseChangelog, updatedFrom } from "./notes";

const all = parseChangelog("# T\n\n## 2.13.0 · 2027-01-02\n\n- c\n\n## 2.12.0 · 2026-12-22\n\n- b\n\n## 2.11.1 · 2026-12-17\n\n- a\n");

describe("release notes", () => {
  it("parses versions, dates and unreleased entries", () => {
    expect(all.map((r) => [r.version, r.date, r.body])).toEqual([["2.13.0", "2027-01-02", "- c"], ["2.12.0", "2026-12-22", "- b"], ["2.11.1", "2026-12-17", "- a"]]);
    expect(parseChangelog("## Unveröffentlicht\n\n- x\n")).toEqual([{ version: null, date: undefined, body: "- x" }]);
  });
  it("reads the real changelogs", () => {
    expect(parseChangelog(german).some((r) => r.version === "2.11.1")).toBe(true);
    expect(parseChangelog(english).length).toBeGreaterThan(0);
  });
  it("compares numerically, pre-releases first", () => {
    expect(compareVersions("2.10.0", "2.9.2")).toBeGreaterThan(0);
    expect(compareVersions("2.0.0-alpha.2", "2.0.0")).toBeLessThan(0);
    expect(compareVersions("2.0.0", "2.0.0")).toBe(0);
  });
  it("shows everything since the last seen version", () => {
    expect(notesSince(all, "2.11.1").map((r) => r.version)).toEqual(["2.13.0", "2.12.0"]);
    expect(notesSince(all, "2.12.0").map((r) => r.version)).toEqual(["2.13.0"]);
  });
  it("explains the Agents view only with the release that brought it", () => {
    expect(introducesAgentsView(notesSince(all, "2.11.1"), all)).toBe(true);
    expect(introducesAgentsView(notesSince(all, "2.12.0"), all)).toBe(false);
  });
  it("appears after updates, not on a first install, a restart or a downgrade", () => {
    expect(updatedFrom("2.12.0", "2.13.0", true)).toBe("2.12.0");
    expect(updatedFrom(null, "2.12.0", true)).toBe("2.11.1");
    expect(updatedFrom(null, "2.12.0", false)).toBe(null);
    expect(updatedFrom("2.12.0", "2.12.0", true)).toBe(null);
    expect(updatedFrom("2.13.0", "2.12.0", true)).toBe(null);
  });
});
