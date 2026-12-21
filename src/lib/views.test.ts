import { describe, expect, it } from "vitest";
import { DEFAULT_LAYOUT, defaultSide, editorShown, isStaged, maximizedArea } from "./views";

const agents = { prefs: { view: "agents" as const }, layout: DEFAULT_LAYOUT.agents };
const classic = { prefs: { view: "classic" as const }, layout: DEFAULT_LAYOUT.classic };
const max = <T extends { layout: object }>(s: T) => ({ ...s, layout: { ...s.layout, maximized: true } });

describe("workbench views", () => {
  it("puts files and commit on the right in the Agents view, on the left in the classic one", () => {
    expect(defaultSide("agents", "project")).toBe("right");
    expect(defaultSide("agents", "commit")).toBe("right");
    expect(defaultSide("agents", "agents")).toBe("left");
    expect(defaultSide("agents", "run")).toBe("bottom");
    expect(defaultSide("classic", "project")).toBe("left");
  });
  it("stages chat, specs and journal only in the Agents view", () => {
    expect(isStaged("agents", "chat")).toBe(true);
    expect(isStaged("agents", "project")).toBe(false);
    expect(isStaged("classic", "chat")).toBe(false);
  });
  it("shows the editor on demand in the Agents view", () => {
    expect(editorShown(classic)).toBe(true);
    expect(editorShown(agents)).toBe(false);
  });
  it("maximizes the centre when the active area shows nothing", () => {
    expect(maximizedArea({ ...agents, active: "stage" })).toBe(null);
    expect(maximizedArea({ ...max(agents), active: "editor" })).toBe("stage");
    expect(maximizedArea({ ...max(agents), active: "bottom" })).toBe("stage");
    expect(maximizedArea({ ...max(agents), active: "right" })).toBe("right");
    expect(maximizedArea({ ...max(classic), active: "stage" })).toBe("editor");
    expect(maximizedArea({ ...max(classic), active: "left" })).toBe("left");
  });
});
