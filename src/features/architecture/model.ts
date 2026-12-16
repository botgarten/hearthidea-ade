/**
 * A Mermaid flowchart as an architecture model: typed elements, nested boundaries and relations.
 * Mermaid's own parser reads the source; this file only interprets what it found.
 */

export type Kind = "person" | "app" | "service" | "database" | "queue" | "external" | "component" | "decision";
export const KINDS: Kind[] = ["person", "app", "service", "database", "queue", "external", "component", "decision"];

export type Dir = "TB" | "LR" | "BT" | "RL";

export interface ArchNode {
  id: string;
  title: string;
  /** Lines under the title, e.g. "service · Go". */
  meta: string[];
  kind: Kind;
  /** Innermost boundary (subgraph) the element belongs to. */
  group?: string;
}
export interface ArchGroup {
  id: string;
  title: string;
  parent?: string;
  /** Index into the boundary palette, used when its content has no dominant kind. */
  tone: number;
  /** The most common kind among the elements directly inside; colours the boundary. */
  kind?: Kind;
}
export interface ArchEdge {
  id: string;
  from: string;
  to: string;
  label: string[];
  dashed: boolean;
  thick: boolean;
  /** Arrowheads at the target / at the source. */
  head: boolean;
  tail: boolean;
}
export interface ArchModel {
  dir: Dir;
  nodes: ArchNode[];
  groups: ArchGroup[];
  edges: ArchEdge[];
}

/** The parts of Mermaid's flowchart database this model reads (FlowDB). */
export interface FlowDbLike {
  getDirection(): string | undefined;
  getVertices(): Map<string, { id: string; text?: string; type?: string; classes: string[] }>;
  getEdges(): { start: string; end: string; text: string; type?: string; stroke?: string; id?: string }[];
  getSubGraphs(): { id: string; title: string; nodes: string[] }[];
}

const ENTITIES: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " ", "#39": "'" };

/** Mermaid label text → display lines: `<br/>` and newlines split, other tags, entities and Markdown emphasis go. */
export function labelLines(text: string | undefined): string[] {
  if (!text) return [];
  return text
    .split(/<br\s*\/?>|\n/i)
    .map((l) =>
      l
        .replace(/<[^>]+>/g, "")
        .replace(/&(#?\w+);/g, (m, e: string) => ENTITIES[e] ?? (e.startsWith("#") ? String.fromCharCode(Number(e.slice(1))) : m))
        .replace(/(\*\*|__|\*|`)/g, "")
        .trim(),
    )
    .filter(Boolean);
}

const SHAPE_KIND: Record<string, Kind> = {
  cylinder: "database", cyl: "database", "lin-cyl": "database", db: "database", database: "database",
  "h-cyl": "queue", das: "queue", "horizontal-cylinder": "queue",
  diamond: "decision", diam: "decision", decision: "decision", question: "decision",
  cloud: "external",
  circle: "component", doublecircle: "component", "sm-circ": "component", "dbl-circ": "component",
};

const WORDS: [Kind, RegExp][] = [
  ["person", /\b(users?|customers?|actors?|persons?|people|developers?|admins?|operators?|humans?|kunden?|nutzer|benutzer)\b/i],
  ["queue", /\b(kafka|rabbitmq|queues?|event ?bus|message ?bus|topics?|sqs|sns|nats|pub\/?sub|kinesis|event ?hub|event ?stream)\b/i],
  ["database", /\b(db|database|datenbank|postgres(ql)?|mysql|mariadb|sqlite|mongo(db)?|redis|dynamo(db)?|cassandra|elasticsearch|opensearch|s3|bucket|blob storage)\b/i],
  ["external", /\b(external|extern|third[- ]party|provider|github|gitlab|stripe|paypal|saas)\b/i],
  ["app", /\b(ui|frontend|front-end|web ?app|webview|browser|mobile|app|ios|android|angular|react|vue|desktop|spa)\b/i],
];

/** The type word that starts a meta line ("service · Go", "event_bus · Kafka"), as a kind. */
const TYPE_WORDS: [Kind, RegExp][] = [
  ["person", /^(user|person|actor|human|role|customer)s?$/],
  ["external", /^(external|ext|third_?party|saas)([_-]\w+)?$/],
  ["queue", /^(event_?bus|queue|topic|stream|broker|message_?bus|events)$/],
  ["database", /^(database|db|datastore|store|storage|cache|bucket|index)$/],
  ["app", /^((mobile|web|desktop|single_page|spa)_?app|app|webapp|frontend|ui|cli|browser)$/],
  ["service", /^(service|microservice|gateway|api|worker|job|function|lambda|backend|server)$/],
  ["component", /^(component|module|library|lib|package|crate)$/],
];

/**
 * What kind of element a vertex is: an explicit class (`:::database`) wins, then a type word leading a
 * meta line, then its shape, then words anywhere in its label.
 */
export function inferKind(shape: string | undefined, classes: string[], text: string, meta: string[] = []): Kind {
  const cls = classes.map((c) => c.toLowerCase()).find((c) => (KINDS as string[]).includes(c));
  if (cls) return cls as Kind;
  for (const m of meta) {
    const w = m.split(/[·|,:]/)[0].trim().toLowerCase().replace(/[\s-]+/g, "_");
    const hit = TYPE_WORDS.find(([, re]) => re.test(w));
    if (hit) return hit[0];
  }
  const byShape = shape ? SHAPE_KIND[shape] : undefined;
  if (byShape === "database" && WORDS[1][1].test(text)) return "queue";
  if (byShape) return byShape;
  for (const [k, re] of WORDS) if (re.test(text)) return k;
  return "service";
}

const DIRS: Record<string, Dir> = { TB: "TB", TD: "TB", BT: "BT", LR: "LR", RL: "RL" };

export function toModel(db: FlowDbLike): ArchModel {
  const subgraphs = db.getSubGraphs();
  const groupIds = new Set(subgraphs.map((s) => s.id));
  // Mermaid lists inner subgraphs before outer ones, so the first subgraph that claims an id is its innermost one.
  const parent = new Map<string, string>();
  for (const s of subgraphs) for (const n of s.nodes) if (!parent.has(n) && n !== s.id) parent.set(n, s.id);

  const depth = (id: string): number => (parent.has(id) ? 1 + depth(parent.get(id)!) : 0);
  // Outer boundaries first, so they draw underneath; tones in reading order.
  const ordered = [...subgraphs].reverse().sort((a, b) => depth(a.id) - depth(b.id));
  const groups: ArchGroup[] = ordered.map((s, i) => ({ id: s.id, title: labelLines(s.title).join(" ") || s.id, parent: parent.get(s.id), tone: i }));

  const nodes: ArchNode[] = [];
  for (const v of db.getVertices().values()) {
    if (groupIds.has(v.id)) continue;
    const lines = labelLines(v.text ?? v.id);
    const [title = v.id, ...meta] = lines;
    nodes.push({ id: v.id, title, meta, kind: inferKind(v.type, v.classes ?? [], lines.join(" "), meta), group: parent.get(v.id) });
  }

  for (const g of groups) {
    const count = new Map<Kind, number>();
    for (const n of nodes) if (n.group === g.id) count.set(n.kind, (count.get(n.kind) ?? 0) + 1);
    const top = [...count].sort((a, b) => b[1] - a[1]);
    if (top.length && (top.length === 1 || top[0][1] > top[1][1])) g.kind = top[0][0];
  }

  const known = new Set([...nodes.map((n) => n.id), ...groupIds]);
  const edges: ArchEdge[] = db
    .getEdges()
    .filter((e) => e.stroke !== "invisible" && known.has(e.start) && known.has(e.end))
    .map((e, i) => {
      const type = e.type ?? "arrow_point";
      return {
        id: `e${i}`,
        from: e.start,
        to: e.end,
        label: labelLines(e.text),
        dashed: e.stroke === "dotted",
        thick: e.stroke === "thick",
        head: type !== "arrow_open",
        tail: type.startsWith("double_"),
      };
    });

  return { dir: DIRS[(db.getDirection() ?? "TB").toUpperCase()] ?? "TB", nodes, groups, edges };
}

/** Element ids and relations, without labels: a dragged layout survives label edits but not structural ones. */
export function signature(m: ArchModel): string {
  const s = [m.nodes.map((n) => `${n.id}@${n.group ?? ""}`).sort().join(","), m.edges.map((e) => `${e.from}>${e.to}`).sort().join(",")].join("|");
  let h = 5381;
  for (let i = 0; i < s.length; i++) h = ((h << 5) + h + s.charCodeAt(i)) | 0;
  return (h >>> 0).toString(36);
}

/** The 0-based line in the diagram source where an element is defined (first mention with a shape), or -1. */
export function definitionLine(source: string, id: string): number {
  const esc = id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const lines = source.split("\n");
  const shaped = new RegExp(`(^|[\\s;&|>])${esc}\\s*(\\[|\\(|\\{|>|@\\{)`);
  const any = new RegExp(`(^|[\\s;&|>])${esc}($|[\\s;&:-])`);
  const i = lines.findIndex((l) => shaped.test(l));
  return i >= 0 ? i : lines.findIndex((l) => any.test(l));
}
