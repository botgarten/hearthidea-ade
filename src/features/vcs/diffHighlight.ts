// Syntax colours for diffs: each hunk side is parsed with the editor's language for the file.
import { Language, LanguageSupport } from "@codemirror/language";
import { highlightTree, tagHighlighter, tags as t } from "@lezer/highlight";
import { languageFor } from "../editor/languages";
import type { DiffLine, Span } from "./diffModel";

const highlighter = tagHighlighter([
  { tag: [t.keyword, t.modifier, t.controlKeyword, t.operatorKeyword, t.definitionKeyword, t.moduleKeyword, t.bool, t.null, t.self], class: "syn-keyword" },
  { tag: [t.string, t.special(t.string), t.character, t.regexp, t.attributeValue], class: "syn-string" },
  { tag: [t.number, t.integer, t.float], class: "syn-number" },
  { tag: [t.lineComment, t.blockComment, t.comment, t.docComment], class: "syn-comment" },
  { tag: [t.typeName, t.className, t.namespace], class: "syn-type" },
  { tag: [t.function(t.variableName), t.function(t.propertyName)], class: "syn-function-call" },
  { tag: [t.definition(t.function(t.variableName)), t.definition(t.function(t.propertyName))], class: "syn-function" },
  { tag: [t.propertyName, t.attributeName], class: "syn-property" },
  { tag: [t.annotation, t.meta, t.processingInstruction], class: "syn-annotation" },
  { tag: [t.tagName, t.angleBracket], class: "syn-tag" },
  { tag: t.heading, class: "syn-markup-heading" },
]);

const MAX_LINES = 6000;

/** Syntax spans by line index. Lines without a known language are missing. */
export async function highlightDiff(lines: DiffLine[]): Promise<Map<number, Span[]>> {
  const out = new Map<number, Span[]>();
  if (lines.length > MAX_LINES) return out;
  const languages = new Map<string, Language | null>();
  for (const path of new Set(lines.map((l) => l.path))) {
    if (!path) continue;
    const ext = await languageFor(path.split("/").pop() ?? path).catch(() => null);
    languages.set(path, ext instanceof LanguageSupport ? ext.language : ext instanceof Language ? ext : null);
  }
  const side = (block: number[], skip: "add" | "del") => {
    const idx = block.filter((i) => lines[i].kind !== skip);
    const language = languages.get(lines[idx[0]]?.path ?? "");
    if (!language) return;
    const starts: number[] = [];
    let text = "";
    for (const i of idx) { starts.push(text.length); text += lines[i].text + "\n"; }
    let k = 0;
    highlightTree(language.parser.parse(text), highlighter, (from, to, cls) => {
      while (k + 1 < starts.length && starts[k + 1] <= from) k++;
      for (let j = k; j < idx.length && starts[j] < to; j++) {
        const a = Math.max(from, starts[j]) - starts[j];
        const b = Math.min(to - starts[j], lines[idx[j]].text.length);
        if (b <= a) continue;
        const list = out.get(idx[j]) ?? [];
        // Context lines are on both sides; the new side wins.
        if (skip === "add" && lines[idx[j]].kind === "ctx") continue;
        list.push({ from: a, to: b, cls });
        out.set(idx[j], list);
      }
    });
  };
  let block: number[] = [];
  const flush = () => { if (block.length) { side(block, "del"); side(block, "add"); } block = []; };
  lines.forEach((l, i) => (l.kind === "hunk" || l.kind === "meta" ? flush() : block.push(i)));
  flush();
  return out;
}
