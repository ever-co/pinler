#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Every YAML file in the `data` folder of a crate fits its schema.
//
//   node tools/check-data-files.mjs [folder]
//   node tools/check-data-files.mjs --self-test
//
// The schema stands beside the file: `pace.yaml` has `pace.schema.json`, all languages of `words.<language>.yaml` have
// `words.schema.json`, and all files of a folder `ready` can have `ready.schema.json` beside the folder.
//
// A row that was read somewhere has the day in `read_on`. A day that has not come yet is refused. A row that was read more
// than 12 months ago goes on counting and is named, so that somebody reads its source again.
import { existsSync, readFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { resolve } from "./api-document.mjs";
import { filesOf } from "./lib/files.mjs";
import { runGuard } from "./lib/guard.mjs";
import { lineOf, readYaml } from "./lib/yaml.mjs";
import { differences } from "./schema-check.mjs";

const DATA = /^crates\/(?:[^/]+\/){1,2}data\/.*\.ya?ml$/;
const isMap = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const own = (map, name) => (Object.hasOwn(map ?? {}, name) ? map[name] : undefined);

function schemaOf(path) {
  const folder = dirname(path);
  const name = basename(path).replace(/\.ya?ml$/, "");
  const beside = [name, name.split(".")[0]].map((file) => `${folder}/${file}.schema.json`);
  return basename(folder) === "data" ? beside : [...beside, `${folder}.schema.json`];
}

/** What is wrong, each with the way to it by name. */
function faults(value, given, document, path) {
  const { $defs, $schema, $id, propertyNames = true, ...schema } = given === true ? {} : resolve(document, given);
  const inner = [];
  const outer = { ...schema };
  if (Array.isArray(value) && isMap(schema.items)) {
    outer.items = true;
    inner.push(...value.map((entry, at) => [entry, schema.items, at + 1]));
  }
  if (isMap(value)) {
    outer.properties = { ...schema.properties };
    for (const name of Object.keys(value)) {
      inner.push([name, propertyNames, name]);
      const described = own(schema.properties, name) ?? (isMap(schema.additionalProperties) ? schema.additionalProperties : undefined);
      if (described === undefined) continue;
      Object.defineProperty(outer.properties, name, { value: true, enumerable: true, configurable: true });
      inner.push([value[name], described, name]);
    }
  }
  const found = differences(value, outer, document).map(({ path: at, text }) => ({ way: `${path}${at === "/" ? "" : at}`, text: wording(text) }));
  return [...found, ...inner.flatMap(([entry, part, name]) => faults(entry, part, document, `${path}/${name}`))];
}

const wording = (text) => text.replace("in the recording", "").replace("is not in the document", "is not in the schema").trim();

/** The days on which something was read, with the way to each. */
function* daysOf(value, path = "") {
  if (value === null || typeof value !== "object") return;
  for (const [name, entry] of Object.entries(value)) {
    if (name === "read_on" && typeof entry === "string") yield { day: entry, path };
    else yield* daysOf(entry, `${path}/${Array.isArray(value) ? Number(name) + 1 : name}`);
  }
}

function problemsIn(root, path, today, old) {
  const schemas = schemaOf(path);
  const schemaPath = schemas.find((file) => existsSync(join(root, file)));
  if (!schemaPath) return [`${path}: ${schemas[0]} is missing`];
  let value;
  let schema;
  try {
    value = readYaml(readFileSync(join(root, path), "utf8"));
    schema = JSON.parse(readFileSync(join(root, schemaPath), "utf8"));
  } catch (error) {
    return [`${path}: ${error.message}`];
  }
  const problems = faults(value, schema, schema, "").map(({ way, text }) => {
    return `${path}: ${way} ${text} (line ${lineOf(value, way.split("/").slice(1))})`;
  });
  const [year, ...rest] = today.split("-");
  const yearAgo = [Number(year) - 1, ...rest].join("-");
  for (const { day, path: row } of daysOf(value)) {
    if (day > today) problems.push(`${path}: ${row} was read on ${day}, and that day has not come yet`);
    else if (day < yearAgo) old.push(`${path} ${row} (${day})`);
  }
  return problems;
}

function check(root) {
  const today = new Date().toISOString().slice(0, 10);
  const files = filesOf(root).filter((path) => DATA.test(path));
  const old = [];
  const problems = files.flatMap((path) => problemsIn(root, path, today, old));
  const reminder = old.length > 0 ? `. Read more than 12 months ago, read again: ${old.join(", ")}` : "";
  return { problems, old, summary: `${files.length} data files fit their schemas${reminder}` };
}

const row = { type: "object", required: ["source"], additionalProperties: false, properties: { source: { type: "string", pattern: "^https://" }, read_on: { type: "string", format: "date" } } };
const table = { type: "object", required: ["rows"], additionalProperties: false, properties: { most: { type: "integer", maximum: 20 }, rows: { type: "object", required: ["*"], propertyNames: { pattern: "^(\\*|[A-Z]{2})$" }, additionalProperties: { $ref: "#/$defs/row" } } }, $defs: { row } };
const list = { type: "array", items: { type: "string", minLength: 2 }, uniqueItems: true };
const folder = "crates/modules/post/data/";
const tableOf = (text) => ({ [`${folder}countries.yaml`]: text, [`${folder}countries.schema.json`]: JSON.stringify(table) });
const good = 'rows:\n  "*": { source: "https://a.example" }\n  US:\n    source: https://b.example\n    read_on: 2026-01-01\n';
const planted = [
  {
    name: "files in order",
    files: {
      ...tableOf(good),
      [`${folder}words.en.yaml`]: "- one\n",
      [`${folder}words.pt-br.yaml`]: "- um\n",
      [`${folder}words.schema.json`]: JSON.stringify(list),
      [`${folder}ready/first.yaml`]: "[ab, cd]\n",
      [`${folder}ready.schema.json`]: JSON.stringify(list),
      "crates/modules/post/tests/other.yaml": "a: &b 1\n",
    },
  },
  { name: "an old row still counts", files: tableOf(`${good}  GB: { source: "https://c.example", read_on: 2020-01-01 }\n`) },
  { name: "no schema", files: { [`${folder}a.yaml`]: "a: 1\n" }, expect: /a\.yaml: .*a\.schema\.json is missing/ },
  { name: "a row without its source", files: tableOf(`${good}  GB: { read_on: 2026-01-01 }\n`), expect: /countries\.yaml: \/rows\/GB\/source is missing \(line 6\)$/ },
  { name: "a row twice", files: tableOf(`${good}  US: { source: "https://c.example" }\n`), expect: /line 6: "US" stands twice/ },
  { name: "the row for all others is missing", files: tableOf("rows: {}\n"), expect: /\/rows\/\* is missing/ },
  { name: "a day that has not come", files: tableOf(`${good}  GB: { source: "https://c.example", read_on: 2999-01-01 }\n`), expect: /\/rows\/GB was read on 2999-01-01/ },
  { name: "a number above the highest", files: tableOf(`most: 21\n${good}`), expect: /\/most 21 is outside the range/ },
  { name: "a name nobody knows", files: tableOf(`${good}more: 1\n`), expect: /\/more is not in the schema/ },
  { name: "a name nobody knows in a row", files: tableOf(`${good}    extra: 1\n`), expect: /\/rows\/US\/extra is not in the schema \(line 6\)/ },
  { name: "a row with a name of another form", files: tableOf(`${good}  gb: { source: "https://c.example" }\n`), expect: /\/rows\/gb "gb" is not written as/ },
  { name: "a value of another form", files: tableOf(good.replace("https://b", "http://b")), expect: /\/rows\/US\/source .* is not written as/ },
  { name: "an entry twice", files: { [`${folder}a.yaml`]: "[ab, ab]", [`${folder}a.schema.json`]: JSON.stringify(list) }, expect: /has an entry twice/ },
  { name: "an entry of another form", files: { [`${folder}a.yaml`]: "- ab\n- 1\n", [`${folder}a.schema.json`]: JSON.stringify(list) }, expect: /a\.yaml: \/2 1 is no string \(line 1\)/ },
  { name: "no YAML", files: tableOf("rows: *x\n"), expect: /line 1: / },
];

await runGuard({ name: "data files", check, planted });
