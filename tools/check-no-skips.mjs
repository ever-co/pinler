#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// No test is left out. A skipped test is green without having run, and a focused one silences all others of its file.
// The tests that need a database get it from `crates/test-utils`, which fails when there is none.
import { readFileSync } from "node:fs";
import { extname, join } from "node:path";
import { lineAt, rustCode, scriptCode } from "./lib/code.mjs";
import { filesOf } from "./lib/files.mjs";
import { runGuard } from "./lib/guard.mjs";

const SCRIPTS = new Set([".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"]);
const SUITE = String.raw`\b(?:it|test|describe|suite|bench|t)(?:\.\w+)*`;

const RUST_RULES = [
  { what: "an ignored test", pattern: /#\[\s*ignore\b|#\[\s*cfg_attr\s*\([^\]]*\bignore\b/g },
];
const SCRIPT_RULES = [
  { what: "a skipped test", pattern: new RegExp(String.raw`${SUITE}\.(?:skip|skipIf|runIf|fixme|todo)\b`, "g") },
  { what: "a skipped test", pattern: /\b(?:xit|xtest|xdescribe)\s*\(/g },
  { what: "a skipped test", pattern: /\b(?:it|test|describe|suite)\([^;{]*\{[^}]*\b(?:skip|todo)\s*:/g },
  { what: "a focused test", pattern: new RegExp(String.raw`${SUITE}\.only\b`, "g") },
  { what: "a focused test", pattern: /\b(?:it|test|describe|suite)\([^;{]*\{[^}]*\bonly\s*:/g },
];

// The app as it was before. Its tests are read when their work moves over.
const BEFORE = /^(?:apps\/(?:api|mcp|web)|packages\/(?:agent-skill|destinations|plugin-sdk|plugins|providers)|scripts)\//;

function problemsIn(path, text) {
  const rust = extname(path) === ".rs";
  const code = rust ? rustCode(text) : scriptCode(text);
  const rules = rust ? RUST_RULES : SCRIPT_RULES;
  return rules.flatMap(({ what, pattern }) =>
    [...code.matchAll(pattern)].map((match) => `${path}:${lineAt(code, match.index)}: ${what}`),
  );
}

function check(root) {
  const files = filesOf(root).filter((path) => {
    const isSource = extname(path) === ".rs" || SCRIPTS.has(extname(path));
    return isSource && !BEFORE.test(path);
  });
  const problems = files.flatMap((path) => problemsIn(path, readFileSync(join(root, path), "utf8")));
  return { problems, summary: `${files.length} files without a skipped test` };
}

const rust = (code) => ({ "crates/core/src/lib.rs": code });
const script = (code) => ({ "apps/app/tests/page.test.ts": code });
const planted = [
  {
    name: "tests in order",
    files: {
      ...rust('// #[ignore] would be wrong\n#[test]\nfn a() {\n    let _ = "#[ignore]";\n}\n'),
      ...script("// test.skip is refused\ntest('it.only in a title', () => { list.skip(2); });\nconst only = 1;\n"),
    },
  },
  { name: "ignore", files: rust("#[test]\n#[ignore]\nfn a() {}\n"), expect: /lib\.rs:2: an ignored test/ },
  { name: "ignore with a reason", files: rust('#[ignore = "slow"]\nfn a() {}\n'), expect: /an ignored test/ },
  { name: "ignore on a system", files: rust("#[cfg_attr(windows, ignore)]\nfn a() {}\n"), expect: /an ignored test/ },
  { name: "skip", files: script("test.skip('a', () => {});\n"), expect: /page\.test\.ts:1: a skipped test/ },
  { name: "skip in a chain", files: script("describe.concurrent.skip('a', f);\n"), expect: /a skipped test/ },
  { name: "skip on a condition", files: script("test.skipIf(noDb)('a', f);\n"), expect: /a skipped test/ },
  { name: "todo", files: script("it.todo('a');\n"), expect: /a skipped test/ },
  { name: "skip as an option", files: script("test('a', { skip: true }, f);\n"), expect: /a skipped test/ },
  { name: "skip with a prefix", files: script("xit('a', f);\n"), expect: /a skipped test/ },
  { name: "skip from inside", files: script("test('a', (t) => t.skip());\n"), expect: /a skipped test/ },
  { name: "only", files: script("describe.only('a', f);\n"), expect: /a focused test/ },
  { name: "only as an option", files: script("test('a', { only: true }, f);\n"), expect: /a focused test/ },
];

await runGuard({ name: "no skipped tests", check, planted });
