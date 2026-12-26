import { expect, it } from "vitest";
import { branchFor } from "./worktrees";

it("names branches after the task", () => {
  const at = new Date(2026, 0, 5, 9, 7, 3);
  expect(branchFor("Füge Gutscheine im Checkout hinzu: bitte!", at)).toBe("agent/fuege-gutscheine-im-checkout-0105-090703");
  expect(branchFor("  ", at)).toBe("agent/session-0105-090703");
  expect(branchFor("--force ../x", at)).toBe("agent/force-x-0105-090703");
});
