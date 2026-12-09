import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { tags as t } from "@lezer/highlight";

/** Syntax colours from the Islands editor schemes (tokens.css --syn-*). */
export const intellijHighlight = syntaxHighlighting(
  HighlightStyle.define([
    { tag: [t.keyword, t.modifier, t.controlKeyword, t.operatorKeyword, t.definitionKeyword, t.moduleKeyword, t.bool, t.null, t.self], color: "var(--syn-keyword)" },
    { tag: [t.string, t.special(t.string), t.character, t.regexp], color: "var(--syn-string)" },
    { tag: t.regexp, color: "var(--syn-regexp)" },
    { tag: t.escape, color: "var(--syn-escape)" },
    { tag: [t.number, t.integer, t.float], color: "var(--syn-number)" },
    { tag: [t.lineComment, t.blockComment, t.comment], color: "var(--syn-comment)", fontStyle: "var(--syn-comment-style, normal)" },
    { tag: t.docComment, color: "var(--syn-doc-comment)", fontStyle: "italic" },
    { tag: [t.typeName, t.className, t.namespace], color: "var(--syn-type)" },
    { tag: [t.function(t.variableName), t.function(t.propertyName)], color: "var(--syn-function-call)" },
    { tag: [t.definition(t.function(t.variableName)), t.definition(t.function(t.propertyName))], color: "var(--syn-function)" },
    { tag: [t.propertyName, t.attributeName], color: "var(--syn-property)" },
    { tag: t.attributeValue, color: "var(--syn-string)" },
    { tag: [t.constant(t.variableName), t.standard(t.variableName)], color: "var(--syn-constant)" },
    { tag: [t.annotation, t.meta, t.processingInstruction], color: "var(--syn-annotation)" },
    { tag: [t.tagName, t.angleBracket], color: "var(--syn-tag)" },
    { tag: t.heading, color: "var(--syn-markup-heading)", fontWeight: "600" },
    { tag: [t.link, t.url], color: "var(--syn-link)", textDecoration: "underline" },
    { tag: t.monospace, color: "var(--syn-markup-code)" },
    { tag: t.emphasis, fontStyle: "italic" },
    { tag: t.strong, fontWeight: "600" },
    { tag: t.invalid, color: "var(--syn-invalid)" },
    { tag: t.inserted, color: "var(--vcs-added)" },
    { tag: t.deleted, color: "var(--danger)" },
    { tag: [t.punctuation, t.separator, t.bracket], color: "var(--syn-punct, inherit)" },
  ]),
);
