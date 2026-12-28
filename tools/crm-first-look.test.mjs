// SPDX-License-Identifier: Apache-2.0
// The numbers of a first look over two made-up sides, counted the slow way: everybody is compared with everybody.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const folder = join(dirname(dirname(fileURLToPath(import.meta.url))), "crates/modules/crm/tests/first-look");
const read = (name) => JSON.parse(readFileSync(join(folder, `${name}.json`), "utf8"));
const here = read("here");
const there = read("there");
const numbers = read("numbers");

const address = (person) => person.address?.trim().toLowerCase();
const site = (company) => {
  const text = company.site?.trim();
  if (text === undefined) return undefined;
  const { hostname } = new URL(text.includes("://") ? text : `https://${text}`);
  return hostname.replace(/^www\./, "").replace(/\.$/, "");
};
const same = (one, other) => one !== undefined && one === other;
const tidy = (text) => text?.trim().split(/\s+/).join(" ").normalize("NFC");
const count = (list, is) => list.filter(is).length;

const pairOf = (person) => here.pairs.find((pair) => pair.id === person.id);
const ticked = here.people.filter((person) => person.project === numbers.answers.project);
const found = ticked.map((person) => {
  const others = there.people.filter((other) => same(address(person), address(other)));
  if (others.length > 0) return { person, others };
  const pair = pairOf(person);
  return { person, others: there.people.filter((other) => other.id === pair?.theirs), byPair: true };
});
const once = found.filter(({ others }) => others.length === 1);
const both = once.map(({ others, ...one }) => ({ ...one, other: others[0] }));
const twice = found.filter(({ others }) => others.length > 1);
const onlyHere = found.filter(({ others }) => others.length === 0).map(({ person }) => person);
const mayGo = onlyHere.filter((person) => person.address && !person.no_email && !person.test);
const taken = new Set([...both.map(({ other }) => other), ...twice.flatMap(({ others }) => others)]);
const onlyThere = there.people.filter((other) => !taken.has(other));
const mayCome = onlyThere.filter((one) => count(there.people, (other) => same(address(one), address(other))) === 1);

const companies = here.companies.map((company) => {
  const bySite = there.companies.filter((other) => same(site(company), site(other)));
  if (bySite.length > 0) return { company, others: bySite, how: "site" };
  const open = there.companies.filter((other) => !(company.site && other.site));
  const byName = open.filter((other) => other.name === company.name);
  const named = count(here.companies, (other) => other.name === company.name);
  const namedThere = count(there.companies, (other) => other.name === company.name);
  const isOnly = named === 1 && namedThere === 1;
  if (byName.length > 0) return { company, others: byName, how: isOnly ? "name" : "same name" };
  const words = (name) => name.split(" ");
  const within = (short, long) => words(short).every((word) => words(long).includes(word));
  const near = open.filter((other) => within(company.name, other.name) || within(other.name, company.name));
  return { company, others: near, how: near.length > 0 ? "near" : "none" };
});
const matched = companies.filter(({ how }) => how === "site" || how === "name");
const theirCompany = (id) => matched.find(({ company }) => company.id === id)?.others[0].id;

/** The two values of a field, ours in the words of the other side. */
function values(field, { person, other }) {
  if (field === "company") return [theirCompany(person.company), other.company];
  return [tidy(person[field]), tidy(other[field])];
}
const fields = Object.entries(numbers.answers.fields);
const differing = (pair, winner) =>
  fields.some(([field, side]) => {
    const [ours, theirs] = values(field, pair);
    return (winner === undefined || side === winner) && ours !== undefined && theirs !== undefined && ours !== theirs;
  });
const filled = (side) =>
  count(both, (pair) =>
    fields.some(([field]) => {
      const pairOfValues = values(field, pair);
      return pairOfValues[side] === undefined && pairOfValues[1 - side] !== undefined;
    }),
  );

test("both files have the size they say", () => {
  for (const side of [here, there]) {
    assert.equal(side.people.length, 1000);
    assert.equal(side.companies.length, 200);
    for (const rows of [side.people, side.companies]) {
      assert.equal(new Set(rows.map((row) => row.id)).size, rows.length);
    }
  }
  for (const [name, groups] of Object.entries(numbers.groups)) {
    const all = groups.reduce((sum, group) => sum + group.count, 0);
    assert.equal(all, name.startsWith("people") ? 1000 : 200, name);
  }
});

test("everybody and everything in the files is made up", () => {
  const texts = [here, there].flatMap((side) => [
    ...side.people.flatMap((person) => (person.address ? [address(person).split("@")[1]] : [])),
    ...side.companies.flatMap((company) => site(company) ?? []),
  ]);
  for (const host of texts) assert.match(host, /^[a-z0-9.-]+\.example$/);
  // These numbers of Berlin are kept free for films and books.
  const phones = [...here.people, ...there.people].flatMap(({ phone }) => phone ?? []);
  for (const phone of phones) assert.match(phone, /^\+49 30 23125 \d{3}$/);
});

test("people are found as worked out by hand", () => {
  const { segment, list } = numbers.answers;
  assert.deepEqual(numbers.people, {
    on_both_sides: both.length,
    another_address: count(both, ({ byPair }) => byPair),
    cannot_be_matched: twice.length,
    only_there: onlyThere.length,
    goes: { nobody: 0, segment: count(mayGo, (person) => person[segment]), everybody: mayGo.length },
    comes: { known: 0, list: count(mayCome, (person) => person.lists?.includes(list)), everybody: mayCome.length },
    want_no_email_only_there: count(both, ({ person, other }) => !person.no_email && other.no_email),
    want_no_email_only_here: count(both, ({ person, other }) => person.no_email && !other.no_email),
    want_no_email_on_both: count(both, ({ person, other }) => person.no_email && other.no_email),
    differ: count(both, (pair) => differing(pair)),
    theirs_wins: count(both, (pair) => differing(pair, "theirs")),
    newer_wins: count(both, (pair) => differing(pair, "newer")),
    newer_is_theirs: count(both, (pair) => differing(pair, "newer") && pair.other.changed_at > pair.person.changed_at),
    filled_here: filled(0),
    filled_there: filled(1),
    never_go_and_want_no_email: count(onlyHere, (person) => person.address && person.no_email),
  });
});

test("companies are found as worked out by hand", () => {
  const how = (kind) => companies.filter((one) => one.how === kind);
  const onlyOurs = how("none").map(({ company }) => company.id);
  const goesWith = (people) => {
    const ids = people.map((person) => person.company);
    return new Set(ids.filter((id) => onlyOurs.includes(id))).size;
  };
  const known = new Set(companies.flatMap(({ others }) => others));
  assert.deepEqual(numbers.companies, {
    by_site: how("site").length,
    by_name: how("name").length,
    questions_same_name: new Set(how("same name").map(({ company }) => company.name)).size,
    questions_name_in_name: how("near").length,
    only_here: onlyOurs.length,
    only_there: count(there.companies, (company) => !known.has(company)),
    added_with_segment: goesWith(mayGo.filter((person) => person[numbers.answers.segment])),
    added_with_everybody: goesWith(mayGo),
  });
  assert.equal(count(companies, ({ others }) => others.length > 1), 2);
});

test("a site is written in ten ways", () => {
  const ways = [
    /^[a-z-]+\.example$/,
    /^www\./,
    /^https:\/\/[a-z-]+\.example$/,
    /^http:\/\/www\.[a-z-]+\.example\/$/,
    /[A-Z]/,
    /\/en\/about\?/,
    /^ .* $/,
    /\.example\.$/,
    /:8443\/$/,
    /[äöü]/,
  ];
  const bySite = companies.filter(({ how }) => how === "site");
  const written = bySite.flatMap(({ company, others }) => [company.site, others[0].site]);
  for (const way of ways.slice(1)) assert.equal(count(written, (text) => way.test(text)), 12, String(way));
  const isPlain = ({ company, others }) => ways[0].test(company.site) && ways[0].test(others[0].site);
  assert.equal(count(bySite, isPlain), 12);
});

test("after a start with the segment each side has each person once", () => {
  const { after_start: after, people, companies: firms } = numbers;
  assert.equal(after.people_here, here.people.length + people.comes.known);
  assert.equal(after.people_there, there.people.length + people.goes.segment);
  assert.equal(after.companies_here, here.companies.length);
  assert.equal(after.companies_there, there.companies.length + firms.added_with_segment);
});
