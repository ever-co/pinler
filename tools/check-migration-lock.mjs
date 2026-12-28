#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// A migration that was released never changes. It has run at every operator already and does not run again, so a change
// to it gives new installations other tables than old ones. What has to change comes in a new migration.
//
//   node tools/check-migration-lock.mjs --release   writes down every migration there is, as a part of a release
//
// Until the first release the list is empty and every migration may still change. A hash covers the migration with the
// functions and constants of its file it uses, without comments and line breaks. `Column::MadeAt` counts as "made_at" and
// `Entity` as the name of its table, so a migration can write the name itself once the entity has lost the column. A
// change in another file is not seen.
import { createHash } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { rustCodeWithoutTests } from "./lib/code.mjs";
import { filesOf } from "./lib/files.mjs";
import { repository, runGuard } from "./lib/guard.mjs";

const LIST = "tools/released-migrations.json";
const SOURCE = /^crates\/(.+)\/src\/.*\.rs$/;
const MIGRATION = /\bimpl\s+MigrationTrait\s+for\s+(\w+)\s*\{/g;
const HELPER = /^(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?(?:fn|const|static)\s+(\w+)/gm;
const TABLE = /table_name\s*=\s*"([^"]+)"/;
const IMPORT = /\buse [^;]+;/g;
const COLUMN = /\b(?:\w+::)*Column::(\w+)/g;
const ENTITY = /\b(?:(\w+)::)?Entity\b/g;
const COMMENT_OR_TEXT = /\/\/[^\n]*|\/\*[\s\S]*?\*\/|\bb?r(#+)"[\s\S]*?"\1|"(?:[^"\\]|\\[\s\S])*"/g;

/** Where the block that opens at or after `from` ends. */
function endOfBlock(code, from) {
  let depth = 0;
  for (let at = from; at < code.length; at += 1) {
    if ("{([".includes(code[at])) depth += 1;
    if ("})]".includes(code[at])) depth -= 1;
    if (depth === 0 && (code[at] === "}" || code[at] === ";")) return at + 1;
  }
  return code.length;
}

const inSnakeCase = (name) => name.replace(/(?<=[a-z0-9])[A-Z]/g, "_$&").toLowerCase();

/** The table of an entity, which stands in the module `name` of the file or is the first one. */
function tableOf(source, name) {
  const start = name ? source.search(new RegExp(String.raw`\bmod\s+${name}\s*\{`)) : 0;
  return source.slice(Math.max(start, 0)).match(TABLE)?.[1] ?? "Entity";
}

/** The text without comments, and with one space wherever there was any. What stands in quotes stays as it is. */
function essence(text, source) {
  const kept = [];
  const without = text.replace(COMMENT_OR_TEXT, (found) => {
    if (found.startsWith("/")) return " ";
    kept.push(found);
    return `\u0000${kept.length - 1}\u0000`;
  });
  const named = without
    .replace(IMPORT, " ")
    .replace(COLUMN, (_, column) => `"${inSnakeCase(column)}"`)
    .replace(ENTITY, (_, name) => `"${tableOf(source, name)}"`);
  const packed = named.replace(/\s+/g, " ").replace(/,(?= ?[)\]}])/g, "").replace(/ ?([^\w\u0000]) ?/g, "$1");
  return packed.replace(/\u0000(\d+)\u0000/g, (_, index) => kept[Number(index)]);
}

function helpersOf(code) {
  const helpers = new Map();
  for (const match of code.matchAll(HELPER)) {
    helpers.set(match[1], { from: match.index, to: endOfBlock(code, match.index) });
  }
  return helpers;
}

/** The migration with everything of its file it uses, in the order of the file. */
function withHelpers(code, text, block) {
  const helpers = helpersOf(code);
  const parts = [block];
  for (const part of parts) {
    for (const [word] of code.slice(part.from, part.to).matchAll(/\b\w+\b/g)) {
      const helper = helpers.get(word);
      if (helper && !parts.includes(helper)) parts.push(helper);
    }
  }
  const inOrder = [...parts].sort((one, other) => one.from - other.from);
  return inOrder.map(({ from, to }) => essence(text.slice(from, to), text)).join("\n");
}

function nameOf(code, text, type) {
  const start = code.search(new RegExp(String.raw`\bimpl\s+MigrationName\s+for\s+${type}\s*\{`));
  if (start === -1) return undefined;
  return text.slice(start, endOfBlock(code, start)).match(/"([^"]+)"/)?.[1];
}

/** `[{ owner, name, hash, path }]`; `owner` is the crate. */
function migrationsIn(path, text) {
  const code = rustCodeWithoutTests(text);
  return [...code.matchAll(MIGRATION)].map((match) => {
    const block = { from: match.index, to: endOfBlock(code, match.index) };
    const name = nameOf(code, text, match[1]) ?? match[1];
    const hash = createHash("sha256").update(withHelpers(code, text, block)).digest("hex");
    return { owner: path.match(SOURCE)[1], name, hash, path };
  });
}

function migrationsOf(files) {
  return Object.entries(files)
    .filter(([path]) => SOURCE.test(path))
    .flatMap(([path, text]) => migrationsIn(path, text));
}

const sourcesOf = (root) => {
  const paths = filesOf(root).filter((path) => SOURCE.test(path));
  return Object.fromEntries(paths.map((path) => [path, readFileSync(join(root, path), "utf8").replaceAll("\r\n", "\n")]));
};

const keyOf = ({ owner, name }) => `${owner}/${name}`;

function releasedIn(root) {
  const file = join(root, LIST);
  return existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : {};
}

function check(root) {
  const released = releasedIn(root);
  const migrations = migrationsOf(sourcesOf(root));
  const known = new Map(migrations.map((migration) => [keyOf(migration), migration]));
  const problems = [];
  for (const [key, hash] of Object.entries(released)) {
    const migration = known.get(key);
    if (!migration) problems.push(`${key} was released and is gone; operators who skipped a version still need it`);
    else if (migration.hash !== hash) problems.push(`${migration.path}: ${key} was released and changed; write a new one`);
  }
  for (const migration of migrations.filter((one) => !(keyOf(one) in released))) {
    const before = Object.keys(released).filter((key) => key.startsWith(`${migration.owner}/`) && key > keyOf(migration));
    if (before.length > 0) problems.push(`${migration.path}: ${keyOf(migration)} is new and comes before ${before[0]}`);
  }
  const count = Object.keys(released).length;
  return { problems, summary: `${migrations.length} migrations, ${count} of them released and unchanged` };
}

/** Adds what is new. What was released before keeps its hash, so a release cannot hide a change. */
function release() {
  const { problems } = check(repository);
  if (problems.length > 0) {
    for (const problem of problems) console.error(`released migrations: ${problem}`);
    process.exitCode = 1;
    return;
  }
  const all = migrationsOf(sourcesOf(repository)).map((migration) => [keyOf(migration), migration.hash]);
  const list = Object.fromEntries(all.sort(([one], [other]) => (one < other ? -1 : 1)));
  writeFileSync(join(repository, LIST), `${JSON.stringify(list, null, 2)}\n`);
}

const PATH = "crates/modules/pins/src/store.rs";
const migration = (type, name, body) =>
  `impl MigrationName for ${type} {\n    fn name(&self) -> &str {\n        "${name}"\n    }\n}\n\n` +
  `impl MigrationTrait for ${type} {\n    async fn up(&self) {\n        ${body}\n    }\n}\n`;
const helper = (text) => `fn kind() -> Column {\n    text("${text}")\n}\n\n`;
const entity = (table) => `mod board {\n    #[sea_orm(table_name = "${table}")]\n    struct Model;\n}\n\n`;
const create = "use board::Column;\n        make(board::Entity, Column::MadeAt, kind(), 1);";
const before = { [PATH]: entity("pins_boards") + helper("kind") + migration("Create", "m0002_pins", create) };
const list = (files) => ({
  [LIST]: JSON.stringify(Object.fromEntries(migrationsOf(files).map((one) => [keyOf(one), one.hash]))),
});
const after = (name, source, expect) => ({ name, files: { [PATH]: source, ...list(before) }, expect });
const planted = [
  { name: "nothing released yet", files: { [PATH]: migration("Create", "m0001_pins", "anything();") } },
  after("the same", before[PATH]),
  after("a comment and a line break", before[PATH].replace("kind(), 1);", "// one\n            kind(),\n            1,\n        );")),
  after(
    "names instead of the entity",
    helper("kind") + migration("Create", "m0002_pins", 'make("pins_boards", "made_at", kind(), 1);'),
  ),
  after("another table for the entity", before[PATH].replace('"pins_boards"', '"pins_walls"'), /was released and changed/),
  after("another column", before[PATH].replace("Column::MadeAt", "Column::SeenAt"), /was released and changed/),
  after("a new one behind it", before[PATH] + migration("Add", "m0003_more", "add();")),
  after("another number", before[PATH].replace("1)", "2)"), /store\.rs: modules\/pins\/m0002_pins was released and changed/),
  after("another text in a helper", before[PATH].replace('"kind"', '"sort"'), /was released and changed/),
  after("gone", "", /modules\/pins\/m0002_pins was released and is gone/),
  after("a new one before it", before[PATH] + migration("Add", "m0001_more", "add();"), /is new and comes before/),
];

if (process.argv[2] === "--release") release();
else await runGuard({ name: "released migrations", check, planted });
