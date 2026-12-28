// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { readYaml } from "./lib/yaml.mjs";

const lines = (...all) => all.join("\n");

test("maps, lists and values", () => {
  const cases = [
    ["", null],
    ["# only a comment\n", null],
    ["a: 1", { a: 1 }],
    ["a: -0.5\nb: null\nc: ~\nd: true\ne:\n", { a: -0.5, b: null, c: null, d: true, e: null }],
    [lines("a:", "  b: x y # a comment", "  c: x#y", "d: http://x.example/#y"), { a: { b: "x y", c: "x#y" }, d: "http://x.example/#y" }],
    [lines("a:", "- 1", "- two", "b: 3"), { a: [1, "two"], b: 3 }],
    [lines("a:", "  - b: 1", "    c: 2", "", "  - b: 3"), { a: [{ b: 1, c: 2 }, { b: 3 }] }],
    [lines("- - 1", "  - 2", "-", "  a: 1", "- x"), [[1, 2], { a: 1 }, "x"]],
    [lines('"NO": no way', "'it''s': \"a\\n\\u20ac\\\"\"", "read_on: 2026-12-23"), { NO: "no way", "it's": 'a\n€"', read_on: "2026-12-23" }],
    [lines("a: [1, x y, 'z, z', [], {b: 1, \"c\": [2]}]", "d: { e: [", "  1, # one", "  2,", "] }"), { a: [1, "x y", "z, z", [], { b: 1, c: [2] }], d: { e: [1, 2] } }],
    [lines("a: >-", "  one", "  two", "", "  three", "b: |-", "  one", "    two", "c: 1"), { a: "one two\nthree", b: "one\n  two", c: 1 }],
    ["a: 49 € is now 59 €", { a: "49 € is now 59 €" }],
    ["__proto__: 1", JSON.parse('{"__proto__": 1}')],
  ];
  for (const [text, value] of cases) {
    assert.deepEqual(readYaml(text), value, text);
    assert.deepEqual(readYaml(text.replaceAll("\n", "\r\n")), value, text);
  }
});

test("what could be read in two ways is refused with its line", () => {
  const cases = [
    ["a: 1\nb: no", /^line 2: write "no" between quotes/],
    ["NO: 1", /^line 1: write "NO" between quotes/],
    ["a: 007", /between quotes, or as a plain number/],
    ["a: 1e3", /plain number/],
    ["a: 12:30", /plain number/],
    ["a: 1\na: 2", /^line 2: "a" stands twice/],
    ["a: {b: 1, b: 2}", /"b" stands twice/],
    ["a:\n\tb: 1", /^line 2: a tab/],
    ["a: 1\n---\nb: 2", /one document/],
    ["a: &x 1", /begins with "&"/],
    ["a: *x", /begins with "\*"/],
    ["a: !!str 1", /begins with "!"/],
    ["a: x: y", /has a meaning/],
    ["a: 'x' y", /has a meaning/],
    ["a: x\n  y", /too far to the right/],
    ["  a: 1\nb: 2", /too far to the left/],
    ["a: [1, 2", /never closed/],
    ["a: 'x", /never closed/],
    ["a: ['x' y]", /a comma/],
    ['a: "\\q"', /is not known/],
    ["a: 1\nb", /a colon is missing/],
    ["a: >\n  b", /begins with ">"/],
    ["a: >-\nb: 1", /one indent/],
  ];
  for (const [text, why] of cases) assert.throws(() => readYaml(text), { message: why }, text);
});
