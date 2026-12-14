// Zet icin CodeMirror dil tanimi (sozdizimi renklendirme) ve zet-lang sitesine
// uyan koyu mor tema. Anahtar sozcukler src/parser.rs'den alindi.
import { StreamLanguage, HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { EditorView } from "@codemirror/view";
import { tags as t } from "@lezer/highlight";

const KEYWORDS = new Set([
  "if", "else", "let", "const", "mut", "while", "for", "in", "by", "scope", "spawn",
  "call", "json", "validate", "success", "return", "break", "continue", "match",
  "struct", "import", "fn", "timeout",
]);
const PURITY = new Set(["det", "nondet", "deterministic", "nondeterministic"]);
const TYPES = new Set(["i64", "f64", "bool", "char", "u8", "Void", "String"]);
const BUILTINS = new Set(["print", "println", "input", "inputln", "error", "__rust__"]);
const ATOMS = new Set(["true", "false"]);

function tokenString(stream, state) {
  while (!stream.eol()) {
    if (stream.match("${")) {
      state.interp = true;
      return "string";
    }
    const ch = stream.next();
    if (ch === "\\") {
      stream.next();
    } else if (ch === '"') {
      state.inString = false;
      return "string";
    }
  }
  return "string";
}

export const zetLanguage = StreamLanguage.define({
  name: "zet",
  startState: () => ({ inString: false, interp: false, depth: 0 }),
  indent(state, textAfter, cx) {
    const depth = Math.max(0, state.depth - (/^\s*\}/.test(textAfter) ? 1 : 0));
    return depth * cx.unit;
  },
  token(stream, state) {
    const style = tokenBase(stream, state);
    if (style === "punctuation") {
      const ch = stream.current();
      if (ch === "{") state.depth++;
      else if (ch === "}") state.depth = Math.max(0, state.depth - 1);
    }
    return style;
  },
  tokenTable: {
    untrusted: t.special(t.typeName),
    purity: t.modifier,
    builtin: t.standard(t.function(t.variableName)),
    function: t.function(t.variableName),
  },
  languageData: { commentTokens: { line: "//" }, closeBrackets: { brackets: ["(", "[", "{", '"'] } },
});

function tokenBase(stream, state) {
  {
    if (state.interp) {
      // ${ ... } ifadesi: ilk } karakterine kadar (parser ile ayni)
      if (stream.peek() === "}") {
        stream.next();
        state.interp = false;
        return "string";
      }
      if (stream.eatSpace()) return null;
      if (stream.match(/^[A-Za-z_][A-Za-z0-9_]*/)) return "variableName";
      stream.next();
      return "operator";
    }
    if (state.inString) return tokenString(stream, state);
    if (stream.eatSpace()) return null;
    if (stream.match("//")) {
      stream.skipToEnd();
      return "comment";
    }
    if (stream.peek() === '"') {
      stream.next();
      state.inString = true;
      return tokenString(stream, state);
    }
    if (stream.match(/^'(\\.|[^'\\])'/)) return "string";
    if (stream.match(/^@[A-Za-z_][A-Za-z0-9_]*/)) return "meta";
    if (stream.match(/^\d+\.\d+/) || stream.match(/^\d+/)) return "number";
    const word = stream.match(/^[A-Za-z_][A-Za-z0-9_]*/);
    if (word) {
      const w = word[0];
      if (w === "Untrusted") return "untrusted";
      if (PURITY.has(w)) return "purity";
      if (KEYWORDS.has(w)) return "keyword";
      if (TYPES.has(w)) return "typeName";
      if (ATOMS.has(w)) return "atom";
      if (BUILTINS.has(w)) return "builtin";
      if (/^[A-Z]/.test(w)) return "className";
      if (stream.match(/^\s*\(/, false)) return "function";
      return "variableName";
    }
    if (stream.match(/^(->|=>|::|\.\.|==|!=|<=|>=|&&|\|\||<<|>>|[+\-*/%=<>!&|^?])/)) return "operator";
    stream.next();
    return "punctuation";
  }
}

export const zetHighlight = HighlightStyle.define([
  { tag: t.keyword, color: "#c084fc", fontWeight: "600" },
  { tag: t.modifier, color: "#f0abfc", fontWeight: "700" },
  { tag: t.special(t.typeName), color: "#fb7185", fontWeight: "700" },
  { tag: t.typeName, color: "#67e8f9" },
  { tag: t.className, color: "#67e8f9" },
  { tag: [t.string, t.special(t.string)], color: "#86efac" },
  { tag: t.number, color: "#fcd34d" },
  { tag: t.atom, color: "#fcd34d" },
  { tag: t.comment, color: "#6b7280", fontStyle: "italic" },
  { tag: t.meta, color: "#f472b6" },
  { tag: t.standard(t.function(t.variableName)), color: "#93c5fd" },
  { tag: t.function(t.variableName), color: "#93c5fd" },
  { tag: [t.function(t.definition(t.variableName)), t.definition(t.variableName)], color: "#e9d5ff" },
  { tag: t.operator, color: "#a1a1aa" },
  { tag: t.punctuation, color: "#71717a" },
  { tag: t.variableName, color: "#e5e7eb" },
  { tag: [t.macroName, t.attributeName], color: "#f472b6" },
  { tag: t.bool, color: "#fcd34d" },
  { tag: t.self, color: "#c084fc" },
  { tag: t.controlKeyword, color: "#c084fc", fontWeight: "600" },
  { tag: t.definitionKeyword, color: "#c084fc", fontWeight: "600" },
]);

export const zetTheme = EditorView.theme(
  {
    "&": { color: "#e5e7eb", backgroundColor: "#0a0a0c", height: "100%" },
    ".cm-scroller": { fontFamily: "var(--mono)", fontSize: "13.5px", lineHeight: "1.65" },
    ".cm-content": { caretColor: "#c084fc", padding: "12px 0" },
    ".cm-cursor, .cm-dropCursor": { borderLeftColor: "#c084fc", borderLeftWidth: "2px" },
    "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection": {
      backgroundColor: "rgba(168, 85, 247, 0.28) !important",
    },
    ".cm-activeLine": { backgroundColor: "rgba(168, 85, 247, 0.06)" },
    ".cm-gutters": {
      backgroundColor: "#0a0a0c",
      color: "#52525b",
      border: "none",
      borderRight: "1px solid rgba(255,255,255,0.05)",
    },
    ".cm-activeLineGutter": { backgroundColor: "rgba(168, 85, 247, 0.10)", color: "#d8b4fe" },
    ".cm-lineNumbers .cm-gutterElement": { padding: "0 10px 0 14px" },
    ".cm-matchingBracket": { backgroundColor: "rgba(168, 85, 247, 0.25)", outline: "none" },
    ".cm-searchMatch": { backgroundColor: "rgba(234, 179, 8, 0.25)" },
    ".cm-tooltip": {
      backgroundColor: "#16161b",
      border: "1px solid rgba(168, 85, 247, 0.35)",
      borderRadius: "8px",
      color: "#e5e7eb",
      boxShadow: "0 12px 30px -8px rgba(0,0,0,0.6)",
    },
    ".cm-tooltip-lint": { padding: "0" },
    ".cm-diagnostic": { padding: "8px 12px", maxWidth: "560px", fontFamily: "var(--sans)", fontSize: "13px" },
    ".cm-diagnostic-error": { borderLeft: "3px solid #ef4444" },
    ".cm-lintRange-error": {
      backgroundImage: "none",
      textDecoration: "underline wavy #ef4444",
      textUnderlineOffset: "3px",
      backgroundColor: "rgba(239, 68, 68, 0.12)",
    },
    ".cm-lint-marker-error": { content: "none" },
    ".cm-panels": { backgroundColor: "#0f0f12", color: "#e5e7eb" },
    ".cm-panels.cm-panels-bottom": { borderTop: "1px solid rgba(255,255,255,0.06)" },
    ".cm-textfield": { backgroundColor: "#050505", border: "1px solid #3f3f46", color: "#e5e7eb" },
    ".cm-button": { backgroundImage: "none", backgroundColor: "#27272a", color: "#e5e7eb", border: "1px solid #3f3f46" },
  },
  { dark: true },
);

export const zetEditorExtensions = [zetLanguage, syntaxHighlighting(zetHighlight), zetTheme];
