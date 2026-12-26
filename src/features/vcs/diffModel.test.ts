import { describe, expect, it } from "vitest";
import { changedRange, changeStarts, parseDiff, segments } from "./diffModel";
import { placeComments, reviewPrompt, type ReviewComment } from "./reviewComments";
import { highlightDiff } from "./diffHighlight";

const DIFF = `diff --git a/src/A.java b/src/A.java
index 1..2 100644
--- a/src/A.java
+++ b/src/A.java
@@ -1,4 +1,4 @@
 class A {
--- old comment
-  int count = 1;
+++ new comment
+  int count = 2;
 }
@@ -10 +10,2 @@ class A
 x
+y
\\ No newline at end of file
`;

describe("parseDiff", () => {
  it("numbers lines and keeps removed lines that look like headers", () => {
    const l = parseDiff(DIFF);
    expect(l.filter((x) => x.kind === "del").map((x) => [x.old, x.text])).toEqual([[2, "-- old comment"], [3, "  int count = 1;"]]);
    expect(l.filter((x) => x.kind === "add").map((x) => [x.neu, x.text])).toEqual([[2, "++ new comment"], [3, "  int count = 2;"], [11, "y"]]);
    expect(l.filter((x) => x.kind === "ctx").map((x) => x.text)).toEqual(["class A {", "}", "x"]);
    expect(l.at(-1)).toMatchObject({ kind: "meta", path: "src/A.java" });
    expect(changeStarts(l).map((i) => l[i].text)).toEqual(["-- old comment", "y"]);
  });
  it("tells the files of a commit apart, also deleted ones", () => {
    const l = parseDiff("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\ndiff --git a/y b/y\n--- a/y\n+++ /dev/null\n@@ -1 +0,0 @@\n-c\n");
    expect(l.filter((x) => x.kind === "del" || x.kind === "add").map((x) => x.path)).toEqual(["x", "x", "y"]);
  });
});

describe("changed words", () => {
  it("marks whole words", () => {
    const r = changedRange("return total(cart);", "return totals(cart);")!;
    expect("return total(cart);".slice(...r.a)).toBe("total");
    expect("return totals(cart);".slice(...r.b)).toBe("totals");
  });
  it("leaves rewritten lines alone", () => expect(changedRange("int a = 1;", "throw new X();")).toBeNull());
  it("cuts segments without losing text", () => {
    const s = segments("int count = 2;", [{ from: 0, to: 3, cls: "k" }], [12, 13]);
    expect(s.map((x) => x.text).join("")).toBe("int count = 2;");
    expect(s.find((x) => x.word)?.text).toBe("2");
    expect(s[0]).toEqual({ text: "int", cls: "k", word: false });
  });
});

describe("syntax colours", () => {
  it("colours each line of both sides", async () => {
    const l = parseDiff(DIFF);
    const h = await highlightDiff(l);
    const i = l.findIndex((x) => x.text === "  int count = 2;");
    expect(h.get(i)?.some((s) => l[i].text.slice(s.from, s.to) === "2" && s.cls === "syn-number")).toBe(true);
    for (const [k, spans] of h) for (const s of spans) expect(s.to).toBeLessThanOrEqual(l[k].text.length);
  });
});

describe("review comments", () => {
  const c = (over: Partial<ReviewComment>): ReviewComment => ({ id: "1", path: "src/A.java", line: 3, side: "new", code: "  int count = 2;", text: "Why 2?", ...over });
  it("follows moved lines and reports lost ones", () => {
    const l = parseDiff(DIFF);
    const p = placeComments(l, [c({ line: 30 }), c({ id: "2", code: "gone" }), c({ id: "3", path: "other" })]);
    expect([...p.at.keys()].map((i) => l[i].text)).toEqual(["  int count = 2;"]);
    expect(p.lost.map((x) => x.id)).toEqual(["2"]);
  });
  it("writes one numbered message", () => {
    const m = reviewPrompt([c({ line: 9, text: "b" }), c({ side: "old", text: "a" })]);
    expect(m).toContain("these 2 comments");
    expect(m).toContain("1. src/A.java:3 (removed line) `int count = 2;` — a\n2. src/A.java:9");
  });
});
