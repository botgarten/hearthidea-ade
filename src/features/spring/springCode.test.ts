import { describe, expect, it } from "vitest";
import { codeMappings, uriPath } from "./SpringCode";
import type { SpringIndexBean } from "../../lib/ipc";

describe("Spring Tools index", () => {
  it("maps file URIs into the project", () => {
    expect(uriPath("/p/shop", "file:///p/shop/src/A%20B.java")).toBe("src/A B.java");
    expect(uriPath("/p/shop/", "file:///other/X.java")).toBe("/other/X.java");
  });

  it("collects request mappings from controller beans", () => {
    const range = (line: number) => ({ start: { line, character: 0 }, end: { line, character: 1 } });
    const bean: SpringIndexBean = {
      name: "c", type: "a.C", location: { uri: "file:///p/C.java", range: range(1) },
      children: [{ path: "/b", httpMethods: ["POST"], range: range(9), children: [] }, { path: "/a", httpMethods: ["GET"], range: range(4) }, { symbolLabel: "not a mapping" }],
    };
    expect(codeMappings([bean]).map((m) => [m.path, m.methods[0], m.line])).toEqual([["/a", "GET", 4], ["/b", "POST", 9]]);
  });
});
