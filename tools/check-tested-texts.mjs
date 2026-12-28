#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Every sentence of the old app that `port/texts.csv` counts as ported stands in a test, for the specs named below.
//
//   node tools/check-tested-texts.mjs [folder]
//   node tools/check-tested-texts.mjs --self-test
//
// The port ledger proves that a sentence is in the new code. This one proves that something would fail if it changed:
// the words stand in a Rust test, a unit test, a browser test, an answer recorded from the old server or the recorded
// tools. A sentence with places, such as `Found {…} new prospects.`, is looked for in pieces, because a test holds it
// with its places filled. A pattern the server reads replies with is no sentence. A spec joins the list once every
// sentence of its own is held.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { parseCsv } from "./csv.mjs";
import { filesOf } from "./lib/files.mjs";
import { runGuard } from "./lib/guard.mjs";

const SPECS = ["022", "030"];
const LEDGER = "port/texts.csv";
const TESTS = [
  /^crates\/.+\/tests?\/.+\.rs$/,
  /^crates\/.+\/tests\.rs$/,
  /^(?:apps|packages)\/.+\.(?:test|spec)\.(?:tsx?|mjs)$/,
  /^tests\/golden\/.+\.json$/,
  /^contracts\/tools\/schemas\/.+\.json$/,
];
const WAITS = /^\/\/ Waits for spec \d{3}\.$/m;
const PLACE = /\$?\{[^{}]*\}/;
const WORD = /\p{L}{3}/u;
const PATTERN = /^\\b/;
const EDGES = /^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu;

/** A text without the marks of the language it is written in: line ends, escapes and curly quotes. */
const plain = (text) =>
  text
    .replace(/\\\r?\n\s*/g, "")
    .replace(/\\[nrt]/g, " ")
    .replace(/\\(["'`])/g, "$1")
    .replace(/’/g, "'")
    .replace(/\s+/g, " ");

/** The words between the places. A sign beside a place may be written another way in a test, as in a pattern. */
function piecesOf(text) {
  const pieces = plain(text).split(PLACE);
  if (pieces.length === 1) return WORD.test(text) ? [pieces[0].trim()] : [];
  return pieces.map((piece) => piece.replace(EDGES, "")).filter((piece) => WORD.test(piece));
}

function check(root) {
  const read = (path) => readFileSync(join(root, path), "utf8");
  if (!existsSync(join(root, LEDGER))) return { problems: [`there is no ${LEDGER}`] };
  const tests = filesOf(root).filter((path) => TESTS.some((pattern) => pattern.test(path)));
  const held = tests
    .map(read)
    .filter((source) => !WAITS.test(source))
    .map(plain)
    .join("\n");
  const rows = parseCsv(read(LEDGER)).filter((row) => SPECS.includes(row.owner) && row.status === "ported" && !PATTERN.test(row.text));
  const problems = rows
    .filter((row) => piecesOf(row.text).some((piece) => !held.includes(piece)))
    .map((row) => `no test holds "${row.text}" (${row.file}:${row.line}, spec ${row.owner})`);
  return { problems, summary: `${rows.length} sentences of spec ${SPECS.join(", ")} stand in a test` };
}

const ledger = (...texts) => ({
  [LEDGER]: ["place,text,file,line,owner,status,target,proof", ...texts.map((text) => `web,"${text.replaceAll('"', '""')}",old.tsx,1,030,ported,new.ts,new.test.ts`), ""].join("\n"),
});
const LOST = /no test holds/;
const planted = [
  {
    name: "sentences in each kind of test",
    files: {
      ...ledger("The page is gone.", "Found {…} new prospects.", 'Give a code. "{…}" is not one.', "It's there.", "Read the list.", "{…} of {…}", "\\b(?:fee|price)\\b"),
      "crates/modules/mentions/src/http/tests/prospects.rs": 'assert_eq!(said, "The page \\\n        is gone.");\n',
      "packages/features/mentions/src/prospects.test.ts": "expect(line).toBe('Found 4 new prospects.');\nexpect(code).toBe('Give a code. \"english\" is not one.');\n",
      "apps/app/tests/e2e/prospects.spec.ts": "await expect(page.getByText('It’s there.')).toBeVisible();\n",
      "contracts/tools/schemas/mentions.json": '{ "description": "Read the list." }\n',
    },
  },
  {
    name: "a sentence that only the code has",
    files: { ...ledger("The page is gone."), "packages/features/mentions/src/texts/en.ts": "export default { gone: 'The page is gone.' };\n" },
    expect: LOST,
  },
  {
    name: "one half of a sentence with a place",
    files: { ...ledger("Found {…} new prospects."), "packages/features/mentions/src/prospects.test.ts": "expect(line).toMatch(/^Found /);\n" },
    expect: LOST,
  },
  {
    name: "a sentence of another spec on the list",
    files: { [LEDGER]: "place,text,file,line,owner,status,target,proof\nserver,The search is over.,old.ts,1,022,ported,new.rs,new.rs::it_ends\n" },
    expect: LOST,
  },
  {
    name: "a browser test that waits for its spec",
    files: {
      ...ledger("The page is gone."),
      "apps/app/e2e/integrated/mentions.spec.mjs": "// Waits for spec 030.\nawait page.getByText('The page is gone.').click();\n",
    },
    expect: LOST,
  },
];

await runGuard({ name: "tested texts", check, planted });
