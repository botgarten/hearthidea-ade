import { describe, expect, it } from "vitest";
import { lineForTop, topForLine, type Anchor } from "./mdSync";

const anchors: Anchor[] = [{ line: 1, top: 0 }, { line: 3, top: 100 }, { line: 13, top: 300 }];

describe("mdSync", () => {
  it("maps source lines to preview positions and back", () => {
    expect(topForLine(anchors, 1)).toBe(0);
    expect(topForLine(anchors, 2)).toBe(50);
    expect(topForLine(anchors, 8)).toBe(200);
    expect(lineForTop(anchors, 100)).toBe(3);
    expect(lineForTop(anchors, 200)).toBe(8);
  });
  it("clamps outside the document", () => {
    expect(topForLine(anchors, 99)).toBe(300);
    expect(lineForTop(anchors, 999)).toBe(13);
    expect(topForLine(anchors, -5)).toBe(0);
  });
});
