import { describe, expect, it } from "vitest";
import type { SpecView } from "../../lib/ipc";
import { progressOf } from "./progress";

const free = (status: SpecView["status"], complete = false) => ({ record: { guided: false } as SpecView["record"], kiss: null, status, tasks: [], complete });
const kiss = (...states: string[]) => ({
  ...free({ requirements: "missing", design: "missing", tasks: "missing" }), record: { guided: true } as SpecView["record"],
  kiss: { steps: ["functional", "technical", "plan", "review", "implement", "final", "complete"].map((step, i) => ({ step, state: states[i] ?? "blocked" })) } as unknown as SpecView["kiss"],
});

describe("spec progress", () => {
  it("asks you to approve drafts and the agent to write missing documents", () => {
    expect(progressOf(kiss("draft", "todo"))).toMatchObject({ current: 0, done: 0, turn: "you" });
    expect(progressOf(kiss("done", "todo"))).toMatchObject({ current: 1, done: 1, turn: "agent" });
    expect(progressOf(kiss("done", "done", "done", "draft"))).toMatchObject({ current: 3, turn: "you" });
    expect(progressOf(kiss("done", "done", "done", "done", "todo"))).toMatchObject({ current: 4, turn: "agent" });
  });
  it("leaves the final steps to you", () => {
    expect(progressOf(kiss("done", "done", "done", "done", "done", "done", "todo")).turn).toBe("you");
    expect(progressOf(kiss(...Array(7).fill("done")))).toMatchObject({ current: -1, done: 7, turn: null });
  });
  it("blocks later phases of a free spec and ends with the implementation", () => {
    expect(progressOf(free({ requirements: "approved", design: "changed", tasks: "missing" })).steps.map((s) => s.state)).toEqual(["done", "changed", "blocked", "blocked"]);
    expect(progressOf(free({ requirements: "approved", design: "approved", tasks: "approved" }))).toMatchObject({ current: 3, turn: "agent" });
    expect(progressOf(free({ requirements: "approved", design: "approved", tasks: "approved" }, true)).current).toBe(-1);
  });
});
