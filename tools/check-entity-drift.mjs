#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Every entity is named in the declaration of its table (`TableDecl::workspace(...).entity(...)`). From then on each test
// with a database compares the two: the columns, their types, and which of them can be empty.
//
// This guard finds the entity nobody named, which nothing would compare.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { lineAt, rustCodeWithoutTests } from "./lib/code.mjs";
import { filesOf } from "./lib/files.mjs";
import { runGuard } from "./lib/guard.mjs";

const SOURCE = /^(crates\/.+)\/src\/.*\.rs$/;
const ENTITY = /#\[sea_orm\(\s*table_name\s*=/g;
const NAMED = /\.entity\s*\(/g;

function check(root) {
  const crates = new Map();
  for (const path of filesOf(root).filter((one) => SOURCE.test(one))) {
    const code = rustCodeWithoutTests(readFileSync(join(root, path), "utf8"));
    const crate = path.match(SOURCE)[1];
    const found = crates.get(crate) ?? { entities: [], named: 0 };
    found.entities.push(...[...code.matchAll(ENTITY)].map((match) => `${path}:${lineAt(code, match.index)}`));
    found.named += [...code.matchAll(NAMED)].length;
    crates.set(crate, found);
  }
  const problems = [...crates].filter(([, { entities, named }]) => named < entities.length).map(
    ([crate, { entities, named }]) =>
      `${crate}: ${entities.length} entities, ${named} of them named with .entity(...) in a TableDecl: ${entities.join(", ")}`,
  );
  const count = [...crates.values()].reduce((sum, { entities }) => sum + entities.length, 0);
  return { problems, summary: `${count} entities are compared with their tables` };
}

const entity = '#[derive(DeriveEntityModel)]\n#[sea_orm(table_name = "pins_boards")]\nstruct Model {}\n';
const named = "fn a() {\n    TableDecl::workspace(NAME).entity(Entity);\n}\n";
const crate = (files) => Object.fromEntries(Object.entries(files).map(([name, code]) => [`crates/modules/pins/src/${name}`, code]));
const planted = [
  { name: "named in another file", files: crate({ "store.rs": entity, "lib.rs": named }) },
  { name: "an entity of a test", files: crate({ "store.rs": `#[cfg(test)]\nmod tests {\n${entity}}\n` }) },
  {
    name: "nobody names it",
    files: crate({ "store.rs": entity, "lib.rs": "fn a() {\n    TableDecl::workspace(NAME);\n}\n" }),
    expect: /crates\/modules\/pins: 1 entities, 0 of them named .*store\.rs:2/,
  },
  { name: "one of two", files: crate({ "store.rs": entity + entity, "lib.rs": named }), expect: /2 entities, 1 of them/ },
  {
    name: "named in a comment",
    files: crate({ "store.rs": entity, "lib.rs": "// .entity(Entity)\n" }),
    expect: /1 entities, 0 of them/,
  },
];

await runGuard({ name: "entities", check, planted });
