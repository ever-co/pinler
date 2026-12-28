// SPDX-License-Identifier: Apache-2.0
// The table of the events that may leave Pinler: what its schema cannot say.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { readYaml } from "./lib/yaml.mjs";

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const read = (file) => readFileSync(join(root, file), "utf8").replaceAll("\r\n", "\n");
const table = readYaml(read("crates/contracts/receivers-api/data/events-out.yaml"));
const events = Object.entries(table.events);

test("an event leaves or stays, and has one name on each side", () => {
  const inside = events.map(([name, event]) => event.inside ?? name);
  const staying = table.stays_inside.flatMap((group) => group.events);
  const all = [...inside, ...staying];
  assert.deepEqual(all.filter((name, place) => all.indexOf(name) !== place), []);
  for (const [name, event] of events) assert.notEqual(event.inside, name, `${name} has the same name inside`);
});

test("the seven events of a list keep the names they always had", () => {
  const seven = ["signup", "confirmed", "unsubscribed", "updated", "suppressed", "erased", "imported"];
  const renamed = events.filter(([, event]) => event.inside !== undefined).map(([name]) => name);
  assert.deepEqual(renamed, seven.map((verb) => `subscriber.${verb}.v1`));
});

test("no example has a field of a person or a secret", () => {
  const list = (file, constant) => {
    const words = new RegExp(`const ${constant}: \\[&str; \\d+\\] = \\[([^\\]]+)\\]`).exec(read(file));
    return [...words[1].matchAll(/"([a-z]+)"/g)].map((word) => word[1]);
  };
  const personal = list("crates/contracts/events/src/personal.rs", "PERSONAL");
  const outside = list("crates/contracts/receivers-api/src/check.rs", "NEVER_OUTSIDE");
  assert.ok(personal.includes("email") && personal.length > 10 && outside.includes("price"));
  const never = [...personal, ...outside];
  const fields = (data) =>
    Object.entries(data).flatMap(([field, value]) => (value?.kind ? [field, ...Object.keys(value)] : [field]));
  for (const [name, event] of events) {
    for (const field of fields(event.data)) {
      const parts = field.replace(/[A-Z]/g, (letter) => ` ${letter.toLowerCase()}`).split(" ");
      assert.deepEqual(parts.filter((part) => never.includes(part)), [], `${name} has ${field}`);
    }
  }
});

test("the address of a record can be filled in from the event", () => {
  for (const [name, event] of events) {
    for (const [, place] of (event.read_at ?? "").matchAll(/\{([a-z]+)\}/g)) {
      const known = place === "project" || place === "record" || `${place}Id` in event.data;
      assert.ok(known, `${name} does not say which ${place}`);
    }
  }
});

test("only what was erased has no address, and an import until its spec names one", () => {
  const gone = events.filter(([, event]) => event.read_at === null).map(([name]) => name);
  assert.deepEqual(gone, ["subscriber.erased.v1", "people.contact.erased.v1", "imports.run.finished.v1"]);
});
