// SPDX-License-Identifier: Apache-2.0
// Source text without its comments and without what stands inside its strings. Every line keeps its number.

const blank = (text) => text.replace(/[^\n]/g, " ");

const RUST = new RegExp(
  [
    String.raw`\/\/[^\n]*`, // a line comment
    String.raw`\/\*[\s\S]*?\*\/`, // a block comment
    String.raw`\bb?r(#+)"[\s\S]*?"\1`, // a raw string
    String.raw`\bb?r"[^"]*"`,
    String.raw`"(?:[^"\\]|\\[\s\S])*"`, // a string
    String.raw`'(?:[^'\\\n]|\\[^\n]{1,8})'`, // a character
  ].join("|"),
  "g",
);

const SCRIPT = new RegExp(
  [
    String.raw`(?<![:\\])\/\/[^\n]*`,
    String.raw`\/\*[\s\S]*?\*\/`,
    String.raw`"(?:[^"\\\n]|\\.)*"`,
    String.raw`'(?:[^'\\\n]|\\.)*'`,
    String.raw`\`(?:[^\`\\]|\\[\s\S])*\``,
  ].join("|"),
  "g",
);

/** Rust code without comments and strings. */
export const rustCode = (text) => text.replace(RUST, blank);

/** JavaScript or TypeScript code without comments and strings. */
export const scriptCode = (text) => text.replace(SCRIPT, blank);

/** Rust code of the product: what stands before the unit tests at the end of a file. */
export function rustCodeWithoutTests(text) {
  const code = rustCode(text);
  const tests = code.search(/#\[cfg\(test\)\]\s*mod\s/);
  return tests === -1 ? code : code.slice(0, tests);
}

/** The number of the line at a position. */
export const lineAt = (text, position) => text.slice(0, position).split("\n").length;
