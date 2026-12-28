#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Copies the parts of the build plan that belong in the repository: the architecture, the porting guide, the testing
// rules and the specs being built. A file with a line that must stay out of the repository is refused whole, with the
// line and the reason, and the plan is never changed to make it pass. A spec goes in whole or not at all, so a copied
// page never links to a page of its spec that stayed out.
//
//   node tools/copy-plan.mjs <plan folder> --names <file> --write    copies what passes, lists what was refused
//   node tools/copy-plan.mjs <plan folder> --names <file>            lists what would be copied and refused
//   node tools/copy-plan.mjs --self-test                             runs tools/copy-plan.test.mjs
//
// The names of products, companies and people from outside Pinler and the Ever family live in a file outside the
// repository, one name per line, so this repository never lists them. Without that file nothing is copied.
//
// Links between copied files are written for their new places. The exit code is 1 when a file was refused.
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, posix, resolve } from "node:path";
import { repository } from "./lib/guard.mjs";
import { startedAs } from "./lib/self-test.mjs";

const PAGES = {
  "architecture.md": "docs/architecture.md",
  "porting-guide.md": "docs/porting-guide.md",
  "testing-and-evidence.md": "docs/testing.md",
};
const SPECS_BEING_BUILT = [17, ...Array.from({ length: 18 }, (_, index) => 20 + index)];
// Pages of a spec folder that are never copied. Such a page keeps its whole spec out.
const NEVER_COPIED = /(?:^|\/)[^/]*(?:owner-decisions|handovers?)[^/]*$/i;

// What keeps a line out of the repository, with the reason a refusal gives.
const RULES = [
  { reason: "says it is confidential", pattern: /\bconfidential\b/i },
  { reason: "is about a launch", pattern: /\b(?:go(?:es|ing)?|becom(?:e|es|ing)|made|making|not(?:hing)?(?: is)?)\s+public\b|\b(?:repository|repositories|repo|project)\s+(?:is|are|stays|remains)\s+private\b|\bprivate (?:repositories|repository|repo)\b|\b(?:never|not yet) in production\b|\bpublic (?:release|on|after|before|until)\b|\blaunch(?:es|ed|ing)?\b|\bgo(?:es|ing)?[- ]live\b/i },
  { reason: "is about prices", pattern: /\bpric(?:e|es|ed|ing)\b|[$€£]\s?\d/i },
  { reason: "is about customers", pattern: /\bcustomers?\b/i },
  { reason: "mentions a person", pattern: /\bowner\s*(?:[:(]|decisions?\b|rule\b|question\b|asked\b|said\b)|\b(?:his|her) (?:word|decision|answer|question)\b|\b(?:he|she) (?:decides|decided|asked|answered)\b|\bthe owner\b|\bowner's\b|\(owner\b|\bowner,? \d{4}-\d{2}-\d{2}/i },
  { reason: "holds a path of a computer", pattern: /\b[A-Za-z]:[\\/]|(?:^|[\s`(])\/[a-z]\// },
  { reason: "holds a path of the plan's own folders", pattern: /\b(?:homelab|_research)\b|workspace[\\/]projects|(?:^|[\s`(]|\.\.\/)(?:research|briefs|reviews|ledger|data)\/|owner-decisions|\bhandovers?\b/i },
  {
    reason: "holds an internal address",
    pattern: /\b(?:10|192\.168|172\.(?:1[6-9]|2\d|3[01]))\.\d{1,3}\.\d{1,3}(?:\.\d{1,3})?\b|\.(?:local|internal|lan|svc)\b/i,
  },
];

/** The names of a names file: one per line, blank lines and lines starting with `#` left out. */
export function readNames(text) {
  const names = text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line !== "" && !line.startsWith("#"));
  if (names.length === 0) throw new Error("the names file holds no name");
  return names;
}

/** The outside names in a line: single words, and two words side by side. */
function namesIn(line, names) {
  const listed = new Set(names.map((name) => name.toLowerCase()));
  const words = line.toLowerCase().match(/[A-Za-z0-9]+/g) ?? [];
  const pairs = words.slice(1).map((word, index) => `${words[index]} ${word}`);
  return [...words, ...pairs].filter((candidate) => listed.has(candidate));
}

/** Why each line of a text must stay out of the repository, as `{ line, reason }`. */
export function screen(text, names) {
  const found = [];
  text.split("\n").forEach((line, index) => {
    const number = index + 1;
    for (const { reason, pattern } of RULES) {
      if (pattern.test(line)) found.push({ line: number, reason });
    }
    const named = namesIn(line, names);
    if (named.length > 0) found.push({ line: number, reason: "names a product, company or person from outside" });
  });
  return found;
}

/** Every Markdown page under a folder, as paths relative to it. */
function pagesUnder(folder, prefix = "") {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const path = prefix === "" ? entry.name : `${prefix}/${entry.name}`;
    if (entry.isDirectory()) return pagesUnder(join(folder, entry.name), path);
    return entry.name.endsWith(".md") ? [path] : [];
  });
}

/** The plan files that are copied, each with its place in the repository. */
export function copiesOf(plan) {
  const copies = Object.entries(PAGES)
    .filter(([from]) => existsSync(join(plan, from)))
    .map(([from, to]) => ({ from, to }));
  const specs = join(plan, "specs");
  const folders = existsSync(specs) ? readdirSync(specs, { withFileTypes: true }) : [];
  const built = folders.filter((entry) => entry.isDirectory() && SPECS_BEING_BUILT.includes(Number(entry.name.slice(0, 3))));
  for (const folder of built) {
    const pages = pagesUnder(join(specs, folder.name));
    copies.push(...pages.map((page) => ({ from: `specs/${folder.name}/${page}`, to: `specs/${folder.name}/${page}` })));
  }
  return copies;
}

/** Links to another copied file, written for the place of the copy. */
export function relinked(text, from, copies) {
  const places = new Map(copies.map((copy) => [copy.from, copy.to]));
  const to = places.get(from);
  return text.replace(/\]\(([^)\s#]+)(#[^)\s]*)?\)/g, (link, target, anchor = "") => {
    if (/^[a-z]+:/i.test(target)) return link;
    const planPath = posix.normalize(posix.join(posix.dirname(from), target));
    const moved = places.get(planPath);
    if (!moved) return link;
    const relative = posix.relative(posix.dirname(to), moved);
    return `](${relative}${anchor})`;
  });
}

const specOf = (path) => /^specs\/[^/]+\//.exec(path)?.[0] ?? path;

/** Why a whole page stays out, before its lines are read. */
function pageRefusals(copy) {
  if (NEVER_COPIED.test(copy.from)) return [{ file: copy.from, reason: "is a page that is never copied" }];
  return [];
}

/** Screens every file and copies those that pass with their whole spec. `write` false copies nothing. */
export function copyPlan(plan, target, { write = false, names } = {}) {
  if (!Array.isArray(names) || names.length === 0) throw new Error("no outside names were given: nothing is copied");
  const copies = copiesOf(plan);
  const texts = new Map(copies.map((copy) => [copy.from, readFileSync(join(plan, copy.from), "utf8")]));
  const refused = copies.flatMap((copy) => {
    const whole = pageRefusals(copy);
    if (whole.length > 0) return whole;
    const found = screen(texts.get(copy.from), names);
    return found.map(({ line, reason }) => ({ file: copy.from, line, reason }));
  });
  const refusedSpecs = new Set(refused.map(({ file }) => specOf(file)));
  const refusedFiles = new Set(refused.map(({ file }) => file));
  const isHeldBack = (copy) => refusedSpecs.has(specOf(copy.from)) && !refusedFiles.has(copy.from);
  const held = copies.filter(isHeldBack);
  const copied = copies.filter((copy) => !refusedSpecs.has(specOf(copy.from)));
  for (const copy of write ? copied : []) {
    const file = join(target, copy.to);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, relinked(texts.get(copy.from), copy.from, copied));
  }
  return { copied, refused, held };
}

function describe({ file, line, reason }) {
  if (line === undefined) return `refused ${file}: it ${reason}`;
  return `refused ${file}:${line}: the line ${reason}`;
}

function report({ copied, refused, held }, write) {
  const verb = write ? "copied" : "would copy";
  for (const { from, to } of copied) console.log(`${verb} ${from} to ${to}`);
  for (const refusal of refused) console.error(describe(refusal));
  for (const { from } of held) console.error(`held back ${from}: another page of its spec was refused`);
  const files = new Set(refused.map(({ file }) => file));
  console.log(`copy plan: ${copied.length} files ${verb}, ${files.size} refused`);
  process.exitCode = files.size === 0 ? 0 : 1;
}

const USAGE = "node tools/copy-plan.mjs <plan folder> --names <file> [--check | --write]";

function main() {
  const [first, ...rest] = process.argv.slice(2);
  const namesAt = rest.indexOf("--names");
  const namesFile = namesAt === -1 ? undefined : rest[namesAt + 1];
  if (!first) {
    console.error(`Name the plan folder: ${USAGE}`);
    process.exitCode = 1;
    return;
  }
  if (!namesFile || !existsSync(namesFile)) {
    console.error(`Name the file of outside names, kept outside the repository: ${USAGE}`);
    process.exitCode = 1;
    return;
  }
  const write = rest.includes("--write") && !rest.includes("--check");
  try {
    const names = readNames(readFileSync(namesFile, "utf8"));
    report(copyPlan(resolve(first), repository, { write, names }), write);
  } catch (error) {
    console.error(`copy plan: ${error.message}`);
    process.exitCode = 1;
  }
}

const { isCommand, isSelfTest } = startedAs(import.meta.url, "copy plan");
if (isCommand && !isSelfTest) main();
