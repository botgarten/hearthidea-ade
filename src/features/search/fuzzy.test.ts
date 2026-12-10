import { describe, expect, it } from "vitest";
import { score } from "./fuzzy";

describe("Search Everywhere ranking", () => {
  it("matches subsequences only", () => {
    expect(score("cks", "CheckoutService.java")).toBeGreaterThan(0);
    expect(score("xyz", "CheckoutService.java")).toBe(0);
    expect(score("", "anything")).toBe(1);
  });

  it("prefers word starts and camel humps over letters inside words", () => {
    expect(score("cs", "CheckoutService.java")).toBeGreaterThan(score("cs", "docs.java"));
    expect(score("vt", "voucher_test.go")).toBeGreaterThan(score("vt", "Activity.kt"));
  });

  it("prefers prefixes, then shorter names", () => {
    expect(score("cart", "CartView.tsx")).toBeGreaterThan(score("cart", "ShoppingCartView.tsx"));
    expect(score("cart", "Cart.ts")).toBeGreaterThan(score("cart", "CartRepository.ts"));
  });
});
