import { describe, expect, it } from "vitest";
import { lineMarks } from "./lineMarks";

describe("lineMarks", () => {
  it("marks added, modified and deleted lines", () => {
    expect(lineMarks("a\nb\nc", "a\nb\nc")).toEqual([]);
    expect(lineMarks("a\nb\nc", "a\nx\nb\nc")).toEqual([{ line: 2, kind: "added" }]);
    expect(lineMarks("a\nb\nc", "a\nB\nc")).toEqual([{ line: 2, kind: "modified" }]);
    expect(lineMarks("a\nb\nc", "a\nc")).toEqual([{ line: 1, kind: "deleted" }]);
  });
});
