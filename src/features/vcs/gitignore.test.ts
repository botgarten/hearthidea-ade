import { describe, expect, it } from "vitest";
import { ignoreChoices, literal } from "./gitignore";

describe("gitignore", () => {
  it("escapes wildcards and trailing spaces", () => {
    expect(literal("a*b?[c].txt")).toBe("a\\*b\\?\\[c].txt");
    expect(literal("x ")).toBe("x\\ ");
    expect(literal("$MAVEN_REPOSITORY$/org")).toBe("$MAVEN_REPOSITORY$/org");
  });

  it("offers file, folder, top folder and extension", () => {
    expect(ignoreChoices("$MAVEN_REPOSITORY$/org/apache/x.pom").map((c) => c.pattern)).toEqual([
      "/$MAVEN_REPOSITORY$/org/apache/x.pom",
      "/$MAVEN_REPOSITORY$/org/apache/",
      "/$MAVEN_REPOSITORY$/",
      "*.pom",
    ]);
    expect(ignoreChoices(".project").map((c) => c.pattern)).toEqual(["/.project"]);
    expect(ignoreChoices(".settings/a.prefs").map((c) => c.pattern)).toEqual(["/.settings/a.prefs", "/.settings/", "*.prefs"]);
    expect(ignoreChoices("Makefile.")).toHaveLength(1);
  });
});
