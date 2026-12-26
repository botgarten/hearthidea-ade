import { describe, expect, it } from "vitest";
import { joinResult, parseConflicts } from "./conflicts";

const file = "a\r\n<<<<<<< HEAD\r\nours\r\n||||||| base\r\nold\r\n=======\r\ntheirs 1\r\ntheirs 2\r\n>>>>>>> main\r\nz\r\n<<<<<<< HEAD\r\n=======\r\nx\r\n>>>>>>> main\r\n";

describe("merge conflicts", () => {
  it("finds both sides, the base and the labels", () => {
    const c = parseConflicts(file)!.filter((s) => s.type === "conflict");
    expect(c).toHaveLength(2);
    expect(c[0]).toMatchObject({ ours: ["ours\r"], base: ["old\r"], theirs: ["theirs 1\r", "theirs 2\r"], oursLabel: "HEAD", theirsLabel: "main" });
    expect(c[1]).toMatchObject({ ours: [], base: null, theirs: ["x\r"] });
  });
  it("puts the results back and keeps everything else as it was", () => {
    const s = parseConflicts(file)!;
    expect(joinResult(s, [["theirs 1\r"], []])).toBe("a\r\ntheirs 1\r\nz\r\n");
    const clean = "no\nconflict\n=======\n";
    expect(joinResult(parseConflicts(clean)!, [])).toBe(clean);
  });
  it("refuses broken markers", () => {
    expect(parseConflicts("<<<<<<< a\nx\n")).toBeNull();
    expect(parseConflicts("<<<<<<< a\n<<<<<<< b\n=======\n>>>>>>> c")).toBeNull();
  });
});
