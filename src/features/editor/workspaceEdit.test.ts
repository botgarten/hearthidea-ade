import { describe, expect, it } from "vitest";
import { applyEdits, planEdit, relativePath } from "./workspaceEdit";

const r = (a: number, b: number, c: number, d: number) => ({ start: { line: a, character: b }, end: { line: c, character: d } });

describe("workspace edits", () => {
  it("applies several edits in any order and keeps CRLF", () => {
    expect(applyEdits("foo(a)\r\nx = foo\r\n", [{ range: r(1, 4, 1, 7), newText: "bar" }, { range: r(0, 0, 0, 3), newText: "bar" }])).toBe("bar(a)\r\nx = bar\r\n");
    expect(applyEdits("a\r\nb", [{ range: r(0, 1, 0, 1), newText: "\nnew" }])).toBe("a\r\nnew\r\nb");
  });
  it("replaces a whole file and never writes into a line break", () => {
    expect(applyEdits("a\nb\n", [{ range: r(0, 0, 3, 0), newText: "c\n" }])).toBe("c\n");
    expect(applyEdits("ab\ncd", [{ range: r(0, 99, 0, 99), newText: "!" }])).toBe("ab!\ncd");
  });
  it("refuses overlapping or misplaced edits", () => {
    expect(applyEdits("abcdef", [{ range: r(0, 0, 0, 3), newText: "x" }, { range: r(0, 2, 0, 4), newText: "y" }])).toBeNull();
    expect(applyEdits("a", [{ range: r(9, 0, 9, 0), newText: "x" }])).toBeNull();
  });
  it("keeps to the project", () => {
    expect(relativePath("file:///p/a%20b/c.ts", "/p/a b")).toBe("c.ts");
    expect(relativePath("file:///p2/c.ts", "/p")).toBeNull();
    expect(relativePath("jdt://contents/x", "/p")).toBeNull();
    expect(planEdit({ changes: { "file:///other/a.ts": [] } }, "/p")).toBeNull();
  });
  it("understands a class rename that moves its file", () => {
    const e = { range: r(0, 0, 0, 1), newText: "B" };
    const plan = planEdit({ documentChanges: [{ textDocument: { uri: "file:///p/A.java" }, edits: [e] }, { kind: "rename", oldUri: "file:///p/A.java", newUri: "file:///p/B.java" }] }, "/p")!;
    expect([...plan.files.keys()]).toEqual(["A.java"]);
    expect(plan.moves).toEqual([{ from: "A.java", to: "B.java" }]);
    expect(planEdit({ documentChanges: [{ kind: "delete", uri: "file:///p/A.java" }] }, "/p")).toBeNull();
  });
});
