import { describe, expect, it } from "vitest";
import type { SandboxSettings } from "../../lib/ipc";
import { mergeImport, sharedPrefs } from "./share";

describe("sharedPrefs", () => {
  it("keeps looks and editor settings with sensible values only", () => {
    expect(sharedPrefs({ theme: "dark", tabSize: 2, uiFontSize: 400, editorFont: "x;}", terminalOnHost: true, defaultAgent: "claude", compact: "yes" }))
      .toEqual({ theme: "dark", tabSize: 2 });
  });
});

describe("mergeImport", () => {
  it("adds entries and upgrades a folder to writable", () => {
    const current = { enabled: true, domains: ["a.com"], ports: [1], folders: [{ path: "~/.m2", write: false }, { path: "~/docs", write: false }] } as SandboxSettings;
    const next = mergeImport(current, { domains: ["a.com", "b.com"], ports: [2], folders: [{ path: "~/.m2", write: true }] });
    expect(next.domains).toEqual(["a.com", "b.com"]);
    expect(next.ports).toEqual([1, 2]);
    expect(next.folders).toEqual([{ path: "~/docs", write: false }, { path: "~/.m2", write: true }]);
    expect(next.enabled).toBe(true);
  });
});
