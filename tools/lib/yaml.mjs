// SPDX-License-Identifier: Apache-2.0
// Reads the part of YAML in which our data files are written, and refuses everything else with its line.
//
// Read are maps, lists, comments, texts between quotes, plain texts on one line, `>-` and `|-` for long texts, and `[…]`
// and `{…}`. What another reader could take for something else is refused: `yes`, `no`, `on` and `off` without quotes, a
// number that begins with 0, a name that stands twice, a tab before a line, anchors, tags and several documents.

const ESCAPES = { n: "\n", t: "\t", r: "\r", "0": "\0", '"': '"', "\\": "\\", "/": "/", e: "\u001b" };
const UNCLEAR = /^(?:yes|no|on|off|y|n)$/i;
const NUMBER = /^-?(?:0|[1-9]\d*)(?:\.\d+)?$/;
const LIKE_A_NUMBER = /^[-+.]?\d[\d_]*(?:[.:eExXoO][\d+a-fA-F_-]*)*$/;
const DAY = /^\d{4}-\d{2}-\d{2}$/;
const PLAIN_START = /^[^\s\-?:,[\]{}#&*!|>'"%@`]|^[-?:][^\s,[\]{}]/;

export class YamlError extends Error {
  constructor(line, why) {
    super(`line ${line}: ${why}`);
    this.line = line;
  }
}

function plainValue(text, line) {
  if (text === "null" || text === "~") return null;
  if (text === "true") return true;
  if (text === "false") return false;
  if (NUMBER.test(text)) return Number(text);
  if (UNCLEAR.test(text)) throw new YamlError(line, `write "${text}" between quotes, it is read as yes or no by some`);
  if (LIKE_A_NUMBER.test(text) && !DAY.test(text)) throw new YamlError(line, `write "${text}" between quotes, or as a plain number`);
  return text;
}

/** For each map that was read, the line of each of its names. */
const lines = new WeakMap();

function put(map, name, value, line) {
  if (Object.hasOwn(map, name)) throw new YamlError(line, `"${name}" stands twice`);
  Object.defineProperty(map, name, { value, enumerable: true, configurable: true, writable: true });
  if (!lines.has(map)) lines.set(map, new Map());
  lines.get(map).set(name, line);
}

/** The line of the last name on this way that was read. An entry of a list has the line of its list. */
export function lineOf(value, way) {
  let line = 1;
  let part = value;
  for (const name of way) {
    line = lines.get(part)?.get(name) ?? line;
    part = Array.isArray(part) ? part[Number(name) - 1] : Object.getOwnPropertyDescriptor(part ?? {}, name)?.value;
    if (part === null || typeof part !== "object") break;
  }
  return line;
}

/** Reads values that stand inside lines: texts, `[…]` and `{…}`. The last two may go over several lines. */
class Inline {
  constructor(lines, line, at) {
    Object.assign(this, { lines, line, at });
  }

  get text() {
    return this.lines[this.line] ?? "";
  }

  get rest() {
    return this.text.slice(this.at);
  }

  fail(why) {
    throw new YamlError(this.line + 1, why);
  }

  /** Passes over spaces and comments, and over ends of lines when `far` is set. */
  skip(far) {
    for (;;) {
      const [space] = /^\s*/.exec(this.rest);
      const isAfterSpace = space.length > 0 || this.at === 0;
      this.at += space.length;
      const isOver = this.rest === "" || (this.rest.startsWith("#") && isAfterSpace);
      if (!isOver) return;
      this.at = this.text.length;
      if (!far) return;
      if (this.line + 1 >= this.lines.length) this.fail("a bracket is never closed");
      this.line += 1;
      this.at = 0;
    }
  }

  quoted() {
    const quote = this.text[this.at];
    let text = "";
    for (this.at += 1; this.at < this.text.length; this.at += 1) {
      const sign = this.text[this.at];
      if (sign === quote) {
        this.at += 1;
        const isDoubled = quote === "'" && this.text[this.at] === "'";
        if (!isDoubled) return text;
        text += "'";
        continue;
      }
      if (sign !== "\\" || quote === "'") {
        text += sign;
        continue;
      }
      this.at += 1;
      const escape = this.text[this.at];
      const digits = { x: 2, u: 4, U: 8 }[escape];
      if (digits) {
        const code = this.text.slice(this.at + 1, this.at + 1 + digits);
        if (!/^[0-9a-f]+$/i.test(code) || code.length < digits) this.fail(`"\\${escape}" needs ${digits} digits`);
        text += String.fromCodePoint(Number.parseInt(code, 16));
        this.at += digits;
      } else if (Object.hasOwn(ESCAPES, escape ?? "")) text += ESCAPES[escape];
      else this.fail(`"\\${escape ?? ""}" is not known`);
    }
    return this.fail("a quote is never closed");
  }

  plain(inBrackets) {
    if (!PLAIN_START.test(this.rest)) this.fail(`write a text that begins with "${this.rest[0]}" between quotes`);
    const ends = inBrackets ? /\s+#|:(?=\s|$|[,[\]{}])|[,[\]{}]/ : /\s+#|:(?=\s|$)/;
    const end = ends.exec(this.rest);
    const text = this.rest.slice(0, end ? end.index : undefined).trimEnd();
    this.at += text.length;
    return text;
  }

  /** A name before a colon. */
  name(inBrackets) {
    const { line } = this;
    const isQuoted = /^['"]/.test(this.rest);
    const text = isQuoted ? this.quoted() : this.plain(inBrackets);
    if (!isQuoted && UNCLEAR.test(text)) throw new YamlError(line + 1, `write "${text}" between quotes, it is read as yes or no by some`);
    return text;
  }

  value(inBrackets = false) {
    const { line } = this;
    if (/^['"]/.test(this.rest)) return this.quoted();
    if (this.rest.startsWith("[")) return this.list();
    if (this.rest.startsWith("{")) return this.map();
    return plainValue(this.plain(inBrackets), line + 1);
  }

  list() {
    const list = [];
    this.at += 1;
    for (this.skip(true); !this.rest.startsWith("]"); this.skip(true)) {
      list.push(this.value(true));
      this.comma("]");
    }
    this.at += 1;
    return list;
  }

  map() {
    const map = {};
    this.at += 1;
    for (this.skip(true); !this.rest.startsWith("}"); this.skip(true)) {
      const { line } = this;
      const name = this.name(true);
      if (!this.rest.startsWith(":")) this.fail(`a colon is missing behind "${name}"`);
      this.at += 1;
      this.skip(true);
      put(map, name, this.value(true), line + 1);
      this.comma("}");
    }
    this.at += 1;
    return map;
  }

  comma(end) {
    this.skip(true);
    if (this.rest.startsWith(",")) this.at += 1;
    else if (!this.rest.startsWith(end)) this.fail(`a comma or "${end}" is missing`);
  }
}

class Blocks {
  constructor(text) {
    this.lines = text.replace(/^\uFEFF/, "").split(/\r?\n/);
    this.line = 0;
  }

  fail(why, line = this.line) {
    throw new YamlError(line + 1, why);
  }

  /** The indent of the next line with something in it, or -1 at the end. */
  next() {
    for (; this.line < this.lines.length; this.line += 1) {
      const text = this.lines[this.line];
      if (/^\s*(?:#.*)?$/.test(text)) continue;
      if (/^ *\t/.test(text)) this.fail("a tab stands before the line");
      if (/^(?:---|\.\.\.|%)/.test(text)) this.fail("a file holds one document, without marks around it");
      return /^ */.exec(text)[0].length;
    }
    return -1;
  }

  block(indent) {
    return /^-(?:\s|$)/.test(this.lines[this.line].slice(indent)) ? this.list(indent) : this.mapOrValue(indent);
  }

  list(indent) {
    const list = [];
    while (this.next() === indent && /^-(?:\s|$)/.test(this.lines[this.line].slice(indent))) {
      const text = this.lines[this.line];
      const inside = /^-\s*(?=[^\s#])/.exec(text.slice(indent));
      if (inside) {
        // What stands behind the dash is a block of its own, moved to the right.
        const deeper = indent + inside[0].length;
        this.lines[this.line] = " ".repeat(deeper) + text.slice(deeper);
        list.push(this.block(deeper));
      } else {
        this.line += 1;
        list.push(this.deeper(indent));
      }
    }
    this.closed(indent);
    return list;
  }

  mapOrValue(indent) {
    const start = new Inline(this.lines, this.line, indent);
    if (!/^[[{]/.test(start.rest)) {
      start.name(false);
      if (start.rest.startsWith(":")) return this.map(indent);
    }
    return this.inline(indent);
  }

  map(indent) {
    const map = {};
    while (this.next() === indent) {
      const { line } = this;
      const inline = new Inline(this.lines, line, indent);
      const name = inline.name(false);
      if (!inline.rest.startsWith(":")) this.fail(`a colon is missing behind "${name}"`);
      inline.at += 1;
      inline.skip(false);
      const long = /^([>|])-\s*(?:#.*)?$/.exec(inline.rest);
      let value;
      this.line += 1;
      if (long) value = this.long(indent, long[1] === ">");
      else if (inline.rest === "") value = this.deeper(indent, true);
      else {
        this.line = line;
        value = this.inline(inline.at);
      }
      put(map, name, value, line + 1);
    }
    this.closed(indent);
    return map;
  }

  closed(indent) {
    if (this.next() > indent) this.fail("this line stands too far to the right");
  }

  /** The block below a name or a dash. A list may stand directly below its name. */
  deeper(indent, isBelowName = false) {
    const next = this.next();
    const isList = next === indent && isBelowName && /^-(?:\s|$)/.test(this.lines[this.line].slice(indent));
    return next > indent || isList ? this.block(next) : null;
  }

  inline(at) {
    const inline = new Inline(this.lines, this.line, at);
    const value = inline.value();
    inline.skip(false);
    if (inline.rest !== "") inline.fail(`write this text between quotes, "${inline.rest[0]}" has a meaning in it`);
    this.line = inline.line + 1;
    return value;
  }

  /** The lines of a long text, joined by spaces or as they stand. */
  long(indent, isFolded) {
    const from = this.line;
    const isInside = (text) => /^\s*$/.test(text) || /^ */.exec(text)[0].length > indent;
    while (this.line < this.lines.length && isInside(this.lines[this.line])) this.line += 1;
    const lines = this.lines.slice(from, this.line).map((text) => text.trimEnd());
    while (lines.at(-1) === "") lines.pop();
    const [first = ""] = lines;
    const depth = /^ */.exec(first)[0].length;
    if (first === "" || lines.some((text) => text !== "" && !text.startsWith(" ".repeat(depth)))) this.fail("a long text needs one indent", from);
    const texts = lines.map((text) => text.slice(depth));
    if (!isFolded) return texts.join("\n");
    if (texts.some((text) => /^\s/.test(text))) this.fail("a long text needs one indent", from);
    return texts.join("\n").replaceAll(/\n+/g, (ends) => (ends.length === 1 ? " " : ends.slice(1)));
  }
}

/** The value of a file. Throws a `YamlError` with the line. */
export function readYaml(text) {
  const blocks = new Blocks(text);
  const indent = blocks.next();
  if (indent < 0) return null;
  const value = blocks.block(indent);
  if (blocks.next() >= 0) blocks.fail("this line stands too far to the left");
  return value;
}
