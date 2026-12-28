// SPDX-License-Identifier: Apache-2.0
// The words and fields of the CRM services: what their schema cannot say.
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { readYaml } from "./lib/yaml.mjs";

const folder = join(dirname(dirname(fileURLToPath(import.meta.url))), "crates", "modules", "crm", "data", "crm");
const files = readdirSync(folder).sort();
const services = files.map((file) => {
  return [file.replace(".yaml", ""), readYaml(readFileSync(join(folder, file), "utf8").replaceAll("\r\n", "\n"))];
});

/** Every part of a file that names a source, with its place. */
function sources(part, place = "") {
  if (part === null || typeof part !== "object") return [];
  const own = part.source === undefined ? [] : [[place, part]];
  return [...own, ...Object.entries(part).flatMap(([name, value]) => sources(value, `${place}/${name}`))];
}

test("three services are described", () => {
  assert.deepEqual(files, ["hubspot.yaml", "pipedrive.yaml", "salesforce.yaml"]);
  for (const [file, service] of services) assert.equal(service.service.toLowerCase(), file);
});

test("each name has a link to the documentation of its own service", () => {
  for (const [file, service] of services) {
    const found = sources(service);
    assert.ok(found.length >= 14, `${file} has ${found.length}`);
    for (const [place, part] of found) {
      const host = new URL(part.source).hostname;
      assert.ok(host.endsWith(`.${file}.com`), `${file}${place} leads to ${host}`);
    }
  }
});

test("a field is there or a sentence says that it is not", () => {
  for (const [file, { people }] of services) {
    const missing = Object.keys(people.has_no ?? {});
    const known = [...Object.keys(people.fields), ...missing].sort();
    assert.deepEqual(known, ["country", "email", "first-name", "language", "last-name", "phone", "role"], file);
  }
});

test("a mark for no e-mail can be set, and none of the files knows a yes", () => {
  for (const [file, { people }] of services) {
    assert.equal(people.no_email.value === undefined, people.no_email.how === "call", file);
    const text = readFileSync(join(folder, `${file}.yaml`), "utf8");
    assert.doesNotMatch(text, /\b(subscribed|opted.?in|opt.?in|consent)\b/i, file);
  }
});

test("a deal is won or lost and never both", () => {
  for (const [file, { outcome }] of services) {
    const both = outcome.deals.won.filter((value) => outcome.deals.lost.includes(value));
    assert.deepEqual(both, [], file);
    const width = [outcome.deals.theirs].flat().length;
    const values = [...outcome.deals.won, ...outcome.deals.lost];
    for (const value of values) assert.equal(value.split(" ").length, width, value);
    const stages = outcome.people?.stages ?? [];
    assert.equal(new Set(stages.map((stage) => stage.theirs)).size, stages.length, file);
  }
});
