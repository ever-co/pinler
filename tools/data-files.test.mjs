// SPDX-License-Identifier: Apache-2.0
// Changes to our own data files that the check has to refuse, and what a schema cannot say about them.
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { readYaml } from "./lib/yaml.mjs";

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const check = join(root, "tools", "check-data-files.mjs");
const DELIVERY = "crates/modules/delivery/data";
const read = (file) => readFileSync(join(root, file), "utf8").replaceAll("\r\n", "\n");

/** What the check says about a data folder after one change. */
async function afterChange(folder, file, from, to) {
  const copy = mkdtempSync(join(tmpdir(), "pinler-data-"));
  try {
    mkdirSync(join(copy, folder), { recursive: true });
    cpSync(join(root, folder), join(copy, folder), { recursive: true });
    const text = read(`${folder}/${file}`);
    const changed = text.replace(from, () => to);
    assert.notEqual(changed, text, `${file} has no ${from}`);
    writeFileSync(join(copy, folder, file), changed);
    const { stdout } = await promisify(execFile)(process.execPath, [check, copy]);
    return stdout;
  } catch (error) {
    if (error.stderr === undefined) throw error;
    return error.stderr;
  } finally {
    rmSync(copy, { recursive: true, force: true });
  }
}

test("a wrong table of countries is refused", async () => {
  const source = /    source: https:\/\/www\.ftc[^\n]*\n/;
  const cases = [
    [source, "", /\/countries\/US\/source is missing/],
    [source, "    source: a book\n", /\/countries\/US\/source .* is not written as/],
    ["read_on: 2026-12-23", "read_on: 2999-01-01", /\/countries\/US was read on 2999-01-01/],
    ["read_on: 2026-12-23", "read_on: null", /\/countries\/US/],
    ["  GB:", "  US:", /"US" stands twice/],
    ['"*":', "PT:", /\/countries\/\* is missing/],
    ["  GB:", "  NO:", /write "NO" between quotes/],
    ["  GB:", "  uk:", /is not written as/],
    ["letter: companies", "letter: maybe", /\/countries\/GB/],
    ["newsletter: consent", "newsletter: allowed", /newsletter "allowed" is not "consent"/],
  ];
  for (const [from, to, problem] of cases) assert.match(await afterChange(DELIVERY, "countries.yaml", from, to), problem);
  const old = await afterChange(DELIVERY, "countries.yaml", "read_on: 2026-12-23", "read_on: 2020-02-29");
  assert.match(old, /fit their schemas\. Read more than 12 months ago, read again: .*countries\.yaml \/countries\/US \(2020-02-29\)/);
});

test("nobody has signed a country, so none is open", () => {
  const { countries } = readYaml(read(`${DELIVERY}/countries.yaml`));
  const signed = Object.entries(countries).filter(([, row]) => row.read_by);
  assert.deepEqual(signed, []);
  const page = read("docs/delivery-countries.md");
  for (const [country, { source }] of Object.entries(countries)) {
    if (country !== "*") assert.ok(page.includes(`\`${country}\``) && page.includes(`(${source})`), country);
  }
});

test("a pace above a ceiling, or without its reason, is refused", async () => {
  const cases = [
    [/a_day:\n    is: 20\n/, "a_day:\n    is: 21\n", /\/letters\/a_day\/is 21 is outside the range/],
    [/reminders:\n    is: 1\n/, "reminders:\n    is: 2\n", /\/letters\/reminders\/is 2 is outside the range/],
    ["in_days: 90", "in_days: 89", /\/letters\/to_one_person\/in_days 89 is outside the range/],
    [/    why: For one sender\. A lower[^\n]*\n/, "", /\/letters\/a_day\/why is missing/],
    ["pause_over_percent: { is: 3,", "pause_over_percent: { is: 4,", /\/health\/bounced\/pause_over_percent\/is 4 is outside/],
    ["good_hours:", "best_hours:", /\/good_hours is missing/],
  ];
  for (const [from, to, problem] of cases) assert.match(await afterChange(DELIVERY, "pace.yaml", from, to), problem);
  const lower = await afterChange(DELIVERY, "pace.yaml", /a_day:\n    is: 20\n/, "a_day:\n    is: 5\n");
  assert.match(lower, /4 data files fit their schemas/);
});

test("the steps of the warm-up go up", () => {
  const { steps, after_that_a_day: last } = readYaml(read(`${DELIVERY}/pace.yaml`)).warm_up;
  assert.deepEqual(steps.map((step) => step.to_day), [7, 14, 28, 56, 63, 70, 77, 84]);
  const numbers = [...steps.map((step) => step.a_day), last.is];
  assert.deepEqual(numbers, [50, 100, 200, 500, 1000, 2000, 4000, 8000, 10000]);
});

test("a list holds each entry once, in small letters", async () => {
  const twice = await afterChange(DELIVERY, "mailbox-providers.yaml", "- hotmail.com\n", "- gmail.com\n");
  assert.match(twice, /mailbox-providers\.yaml: \/domains has an entry twice/);
  const loud = await afterChange(DELIVERY, "shared-addresses.yaml", "- sales\n", "- Sales\n");
  assert.match(loud, /shared-addresses\.yaml: \/names\/\d+ "Sales" is not written as/);
});
