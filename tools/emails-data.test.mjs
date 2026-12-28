// SPDX-License-Identifier: Apache-2.0
// What a schema cannot say about the lines of "Is it ready?" of an e-mail.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { readYaml } from "./lib/yaml.mjs";

const data = join(dirname(dirname(fileURLToPath(import.meta.url))), "crates/modules/emails/data");
const { ready, people, sending } = readYaml(readFileSync(join(data, "emails.yaml"), "utf8"));
const lines = Object.entries(ready);
const placesOf = (text) => [...text.matchAll(/\{([a-z]+)\}/g)].map(([, name]) => name).sort();
const sentencesOf = (text) => text.split(/(?<=[.?!])\s+/);

test("each line is said in sentences of at most 20 words", () => {
  for (const [name, { says, says_one: one }] of lines) {
    for (const sentence of [says, one].filter(Boolean).flatMap(sentencesOf)) {
      assert.ok(sentence.split(/\s+/).length <= 20, `${name}: ${sentence}`);
      assert.match(sentence, /^(\{[a-z]+\}|\p{Lu})/u, `${name}: ${sentence}`);
    }
    assert.match(says, /[.}]$/, name);
  }
});

test("a line about a number of people or things has words for one of them", () => {
  // The first is more than 100,000, and the other one is about every person of the list.
  const never = ["too-many-people", "too-few-to-compare"];
  for (const [name, { says, says_one: one }] of lines) {
    const needed = placesOf(says).includes("n") && !never.includes(name);
    assert.equal(one !== undefined, needed, name);
    if (one) assert.deepEqual(placesOf(one), placesOf(says).filter((place) => place !== "n"), name);
  }
});

test("what has to be done stands first, then what to think about, then what to know", () => {
  const order = ["must", "think", "know"];
  const kinds = lines.map(([, { kind }]) => order.indexOf(kind));
  assert.deepEqual(kinds, kinds.toSorted((one, other) => one - other));
  assert.deepEqual([...new Set(kinds)], [0, 1, 2]);
});

test("what one part promises holds with the numbers of the others", () => {
  const portion = 100;
  assert.equal(sending.most_waiting.is % portion, 0);
  assert.ok(sending.portions_in_a_row.is * portion <= sending.most_waiting.is);
  assert.ok(people.list_counts_days.is < 90, "a list of people is kept for 90 days");
});

const madeUp = (name) => JSON.parse(readFileSync(join(data, "../tests", `${name}.json`), "utf8"));
const sum = (numbers) => numbers.reduce((all, one) => all + one, 0);
const count = (rows) => sum(rows.map((row) => row.how_many));

test("the 1,000 made-up people add up, with every reason among them", () => {
  const made = madeUp("people");
  assert.equal(count(made.groups), 1000);
  const found = {};
  for (const { who, how_many: all, first } of made.groups) {
    assert.equal(sum(Object.values(first)), all, who);
    for (const [reason, people] of Object.entries(first)) found[reason] = (found[reason] ?? 0) + people;
  }
  assert.deepEqual(found, made.expected);
  assert.deepEqual(Object.keys(made.expected), ["gets-it", ...made.order_of_the_reasons]);
});

test("the three rounds go on from the numbers of the people", () => {
  const people = madeUp("people").expected;
  const rounds = madeUp("rounds");
  const { asked, got_after_each: got, asked_second_with_those_who_joined: withNew } = rounds.expected;
  const all = [rounds.first_round, rounds.second_round, rounds.third_round];
  assert.equal(asked[0], people["gets-it"]);
  assert.deepEqual(all.map(count), asked.slice(0, 3));
  const again = (rows) => count(rows.filter((row) => row.again));
  assert.deepEqual([again(all[0]) + again(rounds.left_out_of_the_first), again(all[1]), again(all[2])], asked.slice(1));
  assert.equal(asked[1] + rounds.new_people_of_the_segment, withNew);
  const arrived = all.map((rows) => count(rows.filter((row) => row.line === "got")));
  assert.deepEqual(got, arrived.map((_, at) => sum(arrived.slice(0, at + 1))));
  for (const { was, what } of rounds.left_out_of_the_first) {
    const same = rounds.left_out_of_the_first.filter((row) => row.was === was);
    assert.ok(count(same) <= people[was], what);
  }
});

test("each result of a comparison has its case", () => {
  const { cases, each, people } = madeUp("comparisons");
  const results = ["better", "no-difference", "too-early", "too-few", "not-measured", "ended"];
  assert.deepEqual([...new Set(cases.map((one) => one.result))].sort(), results.sort());
  for (const one of cases) {
    assert.ok(sum(one.got) <= people && one.got.every((got) => got <= each), one.case);
    assert.ok(one.did.every((did, at) => did <= one.got[at]), one.case);
    assert.equal(one.rest_gets === null, one.result === "too-early", one.case);
  }
});
