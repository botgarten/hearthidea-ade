import { describe, expect, it } from "vitest";
import { definitionLine, inferKind, labelLines, signature, toModel, type FlowDbLike } from "./model";
import { applyMoves, dejog, tidy, elbow, layout, roundedPath, visible } from "./layout";

function db(o: { dir?: string; vertices: [string, string, string?, string[]?][]; edges?: [string, string, string?, string?][]; subgraphs?: [string, string, string[]][] }): FlowDbLike {
  return {
    getDirection: () => o.dir,
    getVertices: () => new Map(o.vertices.map(([id, text, type, classes]) => [id, { id, text, type, classes: classes ?? [] }])),
    getEdges: () => (o.edges ?? []).map(([start, end, text, stroke]) => ({ start, end, text: text ?? "", stroke, type: "arrow_point" })),
    getSubGraphs: () => (o.subgraphs ?? []).map(([id, title, nodes]) => ({ id, title, nodes })),
  };
}

const shop = db({
  dir: "TD",
  vertices: [
    ["cust", "Customer<br/>user", "round"],
    ["api", "API gateway<br/>gateway · Kong"],
    ["orders", "Orders<br/>service · Go"],
    ["odb", "Order DB<br/>database · PostgreSQL", "cylinder"],
    ["ev", "Events<br/>Kafka", "cylinder"],
    ["psp", "Payment provider", undefined, ["external"]],
  ],
  edges: [["cust", "api", "HTTPS"], ["api", "orders", "routes"], ["orders", "odb", "reads/writes"], ["orders", "ev", "OrderPlaced", "dotted"], ["orders", "psp", "card payment"]],
  // Mermaid lists inner subgraphs first.
  subgraphs: [["data", "Data", ["odb", "ev"]], ["platform", "Platform", ["api", "orders", "data"]], ["customers", "Customers", ["cust"]]],
});

describe("architecture model", () => {
  it("splits labels into title and meta lines and strips markup", () => {
    expect(labelLines("**Orders**<br/>service &amp; Go\n&lt;id&gt;")).toEqual(["Orders", "service & Go", "<id>"]);
  });

  it("infers element kinds from classes, shapes and words", () => {
    expect(inferKind("cylinder", [], "Order DB")).toBe("database");
    expect(inferKind("cylinder", [], "Events Kafka")).toBe("queue");
    expect(inferKind(undefined, ["external"], "Payments")).toBe("external");
    expect(inferKind(undefined, [], "Customer")).toBe("person");
    expect(inferKind(undefined, [], "Shop app")).toBe("app");
    expect(inferKind(undefined, [], "PaymentClient")).toBe("service");
    expect(inferKind(undefined, [], "Courier app mobile_app · Kotlin", ["mobile_app · Kotlin"])).toBe("app");
    expect(inferKind("cylinder", [], "Events event_bus · Kafka", ["event_bus · Kafka"])).toBe("queue");
    expect(inferKind(undefined, [], "Stripe", ["service · Go"])).toBe("service");
  });

  it("builds nested boundaries, outer ones first", () => {
    const m = toModel(shop);
    expect(m.dir).toBe("TB");
    expect(m.groups.map((g) => [g.id, g.parent])).toEqual([["customers", undefined], ["platform", undefined], ["data", "platform"]]);
    expect(m.groups.find((g) => g.id === "customers")?.kind).toBe("person");
    expect(m.groups.find((g) => g.id === "data")?.kind).toBeUndefined(); // a tie: no dominant kind
    expect(m.nodes.find((n) => n.id === "odb")).toMatchObject({ title: "Order DB", meta: ["database · PostgreSQL"], kind: "database", group: "data" });
    expect(m.edges.find((e) => e.to === "ev")).toMatchObject({ dashed: true, label: ["OrderPlaced"], head: true, tail: false });
  });

  it("keeps the signature across label edits but not structural ones", () => {
    const a = toModel(shop);
    const b = toModel({ ...shop, getVertices: () => new Map([...shop.getVertices()].map(([k, v]) => [k, { ...v, text: v.text + "!" }])) });
    const c = toModel({ ...shop, getEdges: () => shop.getEdges().slice(1) });
    expect(signature(a)).toBe(signature(b));
    expect(signature(a)).not.toBe(signature(c));
  });

  it("finds where an element is defined", () => {
    const src = "flowchart TD\n  A --> B\n  B[(Store)]\n  subgraph G[Group]\n  end";
    expect(definitionLine(src, "B")).toBe(2);
    expect(definitionLine(src, "A")).toBe(1);
    expect(definitionLine(src, "G")).toBe(3);
  });

  it("hides boundaries with their content and kinds", () => {
    const m = toModel(shop);
    const v = visible(m, new Set(["data"]), new Set(["external"]));
    expect(v.nodes.map((n) => n.id).sort()).toEqual(["api", "cust", "orders"]);
    expect(v.groups.map((g) => g.id)).toEqual(["customers", "platform"]);
    expect(v.edges.every((e) => !["odb", "ev", "psp"].includes(e.to))).toBe(true);
  });
});

describe("architecture layout", () => {
  it("places elements inside their boundaries and routes every edge", async () => {
    const m = toModel(shop);
    const l = await layout(m, "TB");
    const inside = (id: string, g: string) => {
      const n = l.nodes.get(id)!, b = l.groups.get(g)!;
      return n.x >= b.x && n.y >= b.y && n.x + n.w <= b.x + b.w && n.y + n.h <= b.y + b.h;
    };
    expect(inside("odb", "data")).toBe(true);
    expect(inside("orders", "platform")).toBe(true);
    expect(inside("cust", "customers")).toBe(true);
    expect([...l.edges.keys()].sort()).toEqual(m.edges.map((e) => e.id).sort());
    expect(l.edges.get("e0")!.label).toBeDefined();
  });

  it("grows boundaries and reroutes edges around a moved element", async () => {
    const m = toModel(shop);
    const base = await layout(m, "TB");
    const before = base.groups.get("platform")!;
    const moved = applyMoves(base, m, { odb: { x: before.x + before.w + 200, y: before.y } });
    expect(moved.groups.get("platform")!.w).toBeGreaterThan(before.w);
    expect(moved.edges.get("e2")).not.toEqual(base.edges.get("e2"));
    expect(moved.edges.get("e0")).toEqual(base.edges.get("e0"));
  });

  it("straightens small steps but keeps the edge on its target", () => {
    const target = { x: 0, y: 100, w: 100, h: 40 };
    expect(dejog([{ x: 50, y: 0 }, { x: 50, y: 50 }, { x: 58, y: 50 }, { x: 58, y: 100 }], target)).toEqual([{ x: 50, y: 0 }, { x: 50, y: 100 }]);
    // Shifting would leave the target: keep the step.
    const narrow = { x: 55, y: 100, w: 20, h: 40 };
    expect(dejog([{ x: 50, y: 0 }, { x: 50, y: 50 }, { x: 62, y: 50 }, { x: 62, y: 100 }], narrow)).toHaveLength(4);
    // Real bends stay.
    expect(dejog([{ x: 0, y: 0 }, { x: 0, y: 50 }, { x: 200, y: 50 }, { x: 200, y: 100 }], { x: 150, y: 100, w: 100, h: 40 })).toHaveLength(4);
  });

  it("snaps ELK's drift at boundary crossings to straight lines", () => {
    const target = { x: 100, y: 557, w: 120, h: 46 };
    // As ELK returned it for an edge into a boundary: 157 → 163.5 → 156.5.
    const pts = tidy([{ x: 157, y: 396 }, { x: 163.5, y: 557 }, { x: 156.5, y: 557 }, { x: 156.5, y: 603 }].map((p, i) => (i === 3 ? { x: 156.5, y: 557 } : p)), target);
    for (let i = 1; i < pts.length; i++) expect(Math.abs(pts[i].x - pts[i - 1].x) < 0.01 || Math.abs(pts[i].y - pts[i - 1].y) < 0.01).toBe(true);
    expect(pts).toEqual([{ x: 157, y: 396 }, { x: 157, y: 557 }]);
  });

  it("routes orthogonally and rounds corners", () => {
    const pts = elbow({ x: 0, y: 0, w: 100, h: 40 }, { x: 300, y: 400, w: 100, h: 40 });
    expect(pts[0]).toEqual({ x: 50, y: 40 });
    expect(pts.at(-1)).toEqual({ x: 300, y: 420 }); // an L: fewer bends than a Z
    for (let i = 1; i < pts.length; i++) expect(pts[i].x === pts[i - 1].x || pts[i].y === pts[i - 1].y).toBe(true);
    expect(roundedPath(pts)).toMatch(/^M50,40 L.* Q.* L300,420$/);
  });
});

describe("rerouting", () => {
  it("goes around a box in the way", () => {
    const a = { x: 0, y: 0, w: 100, h: 40 }, b = { x: 0, y: 300, w: 100, h: 40 }, wall = { x: 0, y: 150, w: 100, h: 40 };
    const pts = elbow({ ...a, x: 0 }, { ...b, x: 300 }, [{ ...wall, x: 120, w: 300 }]);
    const hit = pts.slice(1).some((q, i) => {
      const p = pts[i];
      return Math.max(p.x, q.x) > 120 && Math.min(p.x, q.x) < 420 && Math.max(p.y, q.y) > 150 && Math.min(p.y, q.y) < 190;
    });
    expect(hit).toBe(false);
  });
});
