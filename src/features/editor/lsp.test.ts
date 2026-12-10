import { describe, expect, it } from "vitest";
import { lspServerFor, lspSnippetToCm } from "./lsp";

describe("lspSnippetToCm", () => {
  it("keeps plain text and escapes braces", () => {
    expect(lspSnippetToCm("foo")).toBe("foo");
    expect(lspSnippetToCm("if (x) {\n\t$0\n}")).toBe("if (x) \\{\n\t${0}\n\\}");
  });
  it("converts tab stops and placeholders", () => {
    expect(lspSnippetToCm("println(${1:x})$0")).toBe("println(${1:x})${0}");
    expect(lspSnippetToCm("substring(${1:beginIndex}, ${2:endIndex})")).toBe("substring(${1:beginIndex}, ${2:endIndex})");
    expect(lspSnippetToCm("f($1, ${2})")).toBe("f(${1}, ${2})");
  });
  it("flattens nested placeholders, choices and variables", () => {
    expect(lspSnippetToCm("${1:new ${2:Foo}()}")).toBe("${1:new Foo()}");
    expect(lspSnippetToCm("${1|public,private|} x")).toBe("${1:public} x");
    expect(lspSnippetToCm("${TM_FILENAME:Main}.java")).toBe("Main.java");
    expect(lspSnippetToCm("$TM_SELECTED_TEXT!")).toBe("!");
  });
  it("handles escapes", () => {
    expect(lspSnippetToCm("cost \\$5 \\} done")).toBe("cost $5 \\} done");
    expect(lspSnippetToCm("${1:a\\}b}")).toBe("${1:ab}");
  });
});

describe("lspServerFor", () => {
  it("maps extensions", () => {
    expect(lspServerFor("src/Main.java")).toBe("java");
    expect(lspServerFor("a/b.TSX")).toBe("typescript");
    expect(lspServerFor("x.cjs")).toBe("typescript");
    expect(lspServerFor("main.go")).toBe("go");
    expect(lspServerFor("lib.rs")).toBe("rust");
    expect(lspServerFor(".github/workflows/ci.yml")).toBe("yaml");
    expect(lspServerFor("src/main/resources/application-dev.properties")).toBe("spring");
    expect(lspServerFor("log4j.properties")).toBeNull();
    expect(lspServerFor("README.md")).toBeNull();
    expect(lspServerFor("Makefile")).toBeNull();
  });
});
