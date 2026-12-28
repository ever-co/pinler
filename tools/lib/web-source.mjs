// SPDX-License-Identifier: Apache-2.0
// Reads a TypeScript file, with or without markup, far enough to tell code from what a person sees. It needs no
// installed package, as every guard.

const SPACE = /\s/;
const LETTER = /[A-Za-z_$]/;
const WORD = /[\w$]/;
const ATTRIBUTE = /[\w$:.-]/;
/** After one of these words an expression begins, so `<` opens markup and `/` a pattern. */
const BEFORE_EXPRESSION = new Set(["return", "case", "default", "typeof", "await", "yield", "else", "do", "in", "of"]);
/** How much of the code in front of a string is kept. */
const REMEMBERED = 400;
const ENDS_EXPRESSION = /[\w$)\]'"`]/;

/**
 * Everything a check asks about:
 * - `strings`: `{ value, at, before, place }`. `before` is the code in front of it without spaces, `place` is
 *   `{ kind: "child" | "attribute", name, depth }` for a string inside `{…}` of markup, and `null` elsewhere.
 * - `texts`: `{ value, at }`, what stands between two tags.
 * - `attributes`: `{ name, value, at }`, for a value without braces.
 * - `code`: the file with strings, comments and texts blanked out. Positions stay.
 */
export function readSource(text, hasMarkup) {
  const found = { strings: [], texts: [], attributes: [] };
  const code = text.split("");
  let at = 0;
  let before = "";

  const blank = (from, to) => {
    for (let position = from; position < to; position += 1) if (code[position] !== "\n") code[position] = " ";
  };
  const note = (signs) => {
    before = (before + signs).slice(-REMEMBERED);
  };
  const startsWith = (signs) => text.startsWith(signs, at);

  function skipComment() {
    const isLine = startsWith("//");
    if (!isLine && !startsWith("/*")) return false;
    const end = isLine ? text.indexOf("\n", at) : text.indexOf("*/", at + 2) + 2;
    const stop = end === -1 || end === 1 ? text.length : end;
    blank(at, stop);
    at = stop;
    return true;
  }

  /** Whether the code so far ends where an expression may begin. */
  function expectsExpression() {
    const word = /([A-Za-z_$][\w$]*)$/.exec(before)?.[1];
    if (word) return BEFORE_EXPRESSION.has(word);
    return !ENDS_EXPRESSION.test(before.at(-1) ?? "(");
  }

  function readQuoted(place) {
    const quote = text[at];
    const start = at;
    at += 1;
    while (at < text.length && text[at] !== quote) at += text[at] === "\\" ? 2 : 1;
    at += 1;
    found.strings.push({ value: text.slice(start + 1, at - 1), at: start, before, place });
    blank(start, at);
    note(quote);
  }

  function readTemplate(place) {
    const start = at;
    const earlier = before;
    let value = "";
    at += 1;
    while (at < text.length && text[at] !== "`") {
      if (startsWith("${")) {
        at += 2;
        before = `${earlier}(`;
        readCode("}", null);
        at += 1;
        value += "…";
        continue;
      }
      const length = text[at] === "\\" ? 2 : 1;
      value += text.slice(at, at + length);
      blank(at, at + length);
      at += length;
    }
    at += 1;
    found.strings.push({ value, at: start, before: earlier, place });
    before = `${earlier}\``;
  }

  function skipPattern() {
    const start = at;
    let isInSet = false;
    at += 1;
    while (at < text.length && text[at] !== "\n" && (text[at] !== "/" || isInSet)) {
      if (text[at] === "[") isInSet = true;
      if (text[at] === "]") isInSet = false;
      at += text[at] === "\\" ? 2 : 1;
    }
    at += 1;
    while (WORD.test(text[at] ?? "")) at += 1;
    blank(start, at);
    note("/pattern/)");
  }

  /** `<T,>(…)` and `<T extends …>` are types. */
  const opensMarkup = () => hasMarkup && /^<(?:>|[A-Za-z][\w$.:-]*(?!\s*,|\s+extends\b)(?=[\s/<>]))/.test(text.slice(at, at + 200));

  /** Reads code up to the sign that closes it. `place` says where in markup it stands. */
  function readCode(closing, place) {
    const open = [];
    while (at < text.length) {
      const sign = text[at];
      const here = place && { ...place, depth: open.length };
      if (open.length === 0 && sign === closing) return;
      if (SPACE.test(sign)) at += 1;
      else if (skipComment()) continue;
      else if (sign === '"' || sign === "'") readQuoted(here);
      else if (sign === "`") readTemplate(here);
      else if (sign === "/" && expectsExpression()) skipPattern();
      else if (sign === "<" && expectsExpression() && opensMarkup()) readElement();
      else if (LETTER.test(sign)) {
        const start = at;
        while (WORD.test(text[at] ?? "")) at += 1;
        const isApart = WORD.test(before.at(-1) ?? "");
        note(`${isApart ? " " : ""}${text.slice(start, at)}`);
      } else {
        if ("([{".includes(sign)) open.push(sign);
        if (")]}".includes(sign)) open.pop();
        note(sign);
        at += 1;
      }
    }
  }

  function skipSpace() {
    while (at < text.length && (SPACE.test(text[at]) || skipComment())) if (SPACE.test(text[at] ?? "")) at += 1;
  }

  function readName(signs) {
    const start = at;
    while (signs.test(text[at] ?? "")) at += 1;
    return text.slice(start, at);
  }

  function readBraces(place) {
    at += 1;
    before = "{";
    readCode("}", place);
    at += 1;
  }

  function readAttributeValue(name) {
    const sign = text[at];
    if (sign === "{") {
      readBraces({ kind: "attribute", name });
      return;
    }
    const start = at;
    at = text.indexOf(sign, at + 1) + 1;
    found.attributes.push({ name, value: text.slice(start + 1, at - 1), at: start });
    blank(start, at);
  }

  function readAttributes() {
    for (;;) {
      skipSpace();
      if (at >= text.length || text[at] === ">" || startsWith("/>")) return;
      if (text[at] === "{") {
        readBraces(null);
        continue;
      }
      const name = readName(ATTRIBUTE);
      if (!name) {
        at += 1;
        continue;
      }
      skipSpace();
      if (text[at] !== "=") continue;
      at += 1;
      skipSpace();
      readAttributeValue(name);
    }
  }

  function readChildren() {
    while (at < text.length) {
      const start = at;
      while (at < text.length && text[at] !== "<" && text[at] !== "{") at += 1;
      const value = text.slice(start, at);
      if (value.trim()) found.texts.push({ value: value.trim(), at: start + value.search(/\S/) });
      blank(start, at);
      if (startsWith("</")) {
        at = text.indexOf(">", at) + 1;
        return;
      }
      if (text[at] === "{") readBraces({ kind: "child", name: "" });
      else readElement();
    }
  }

  function readElement() {
    at += 1;
    readName(ATTRIBUTE);
    // The type of a generic component: `<Choices<string> …>`.
    if (text[at] === "<") at = text.indexOf(">", at) + 1;
    readAttributes();
    const isClosed = startsWith("/>");
    at += isClosed ? 2 : 1;
    if (!isClosed) readChildren();
    before = ")";
  }

  readCode("", null);
  return { ...found, code: code.join("") };
}
