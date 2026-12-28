#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Every text a browser test of the web app looks for stands, word for word, where the app takes its texts from.
//
//   node tools/check-spec-strings.mjs [folder]
//   node tools/check-spec-strings.mjs --self-test
//
// A test looks for a text when it finds an element by it (`getByText`, `getByLabel`, `getByPlaceholder`, `getByTitle`,
// `getByAltText`, the `name` of `getByRole`, `hasText`) or expects it (`toHaveText`, `toContainText`). The text has to
// stand in a catalogue (a file under `texts/`, or the `labels` of a feature), in a sentence of the server, or in what
// the tests made themselves: their data, the answers of the stand-in server and the parts of test builds. It may be a
// piece of such a text, or the whole text with its places filled: `{name}` of a catalogue or of the server, `${…}` of a
// template, `{…}` beside the words of markup. Texts may also stand side by side with a sign the markup writes between
// them, as `harbor-cafe.example.com · US`. A test that waits for a part of the app is read once it runs.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { lineAt } from "./lib/code.mjs";
import { filesOf } from "./lib/files.mjs";
import { runGuard } from "./lib/guard.mjs";
import { readSource } from "./lib/web-source.mjs";
import { waitingTests } from "./waiting-tests.mjs";

const BROWSER_TESTS = /^apps\/app\/(?:tests|e2e)\/.*\.(?:ts|mjs)$/;
const WEB_SOURCES = /^(?:apps\/app\/src|packages\/(?:shell|(?:contract|features|kit|runtime)\/[^/]+)\/src)\/.*\.tsx?$/;
const UNIT_TESTS = /\.(?:test|golden)\.tsx?$/;
const CATALOGUE = /\/texts\/[a-z-]+\.ts$/;
const ONLY_IN_TESTS = [/^packages\/features\/fixture\//, /^apps\/app\/src\/gallery\//];
const SERVER = /^crates\/.*\.rs$/;

// `before` is the code in front of a string, without spaces and with every string reduced to its quote.
const LOOKS_FOR = [
  /\bgetBy(?:Text|Label|Placeholder|Title|AltText)\($/,
  /\bgetByRole\([^(){}]*\{[^{}]*\bname:$/,
  /\bhasText:$/,
  /\.(?:toHaveText|toContainText)\((?:\[(?:['"`],)*)?$/,
];
const TITLE = /\b(?:test|describe|step)(?:\.\w+)*\($/;
const LABELS = /\blabels[:=]\{en:\{[^{}]*$/;
const CATALOGUE_PLACE = /\{\w+\}/;
const SERVER_PLACE = /\{[^{}]*\}/;
// Comments and characters are matched only to be passed over.
const RUST_TOKENS = /\/\/[^\n]*|\/\*[\s\S]*?\*\/|\bb?r(#*)"([\s\S]*?)"\1|"((?:[^"\\]|\\[\s\S])*)"|'(?:[^'\\\n]|\\[^\n]{1,8})'/g;
const HOLE = "\u0000";
const WORD = /\p{L}{3}/u;
const SIGN = /^[^\p{L}\p{N}\s]{1,3}$/u;

const looksFor = ({ before }) => LOOKS_FOR.some((pattern) => pattern.test(before));
const spaced = (text) => text.replace(/\s+/g, " ").trim();
const escaped = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** A text as pieces between its places. */
function textWithPlaces(text, place) {
  const pieces = spaced(text.split(place).join(HOLE)).split(HOLE);
  return { pieces, whole: new RegExp(`^${pieces.map(escaped).join(".+")}$`) };
}

function holds(text, found) {
  if (text.pieces.some((piece) => piece.includes(found))) return true;
  // A text made of places and a letter or two, as `${name}: ${count}`, would hold almost anything.
  const hasWords = text.pieces.some((piece) => WORD.test(piece));
  return hasWords && text.pieces.length > 1 && text.whole.test(found);
}

/** The words between two tags, with a place on each side where `{…}` stands next to them. */
function markupTexts(source, raw) {
  return source.texts.map(({ value, at }) => {
    const isAfterCode = raw.slice(0, at).trimEnd().endsWith("}");
    const isBeforeCode = raw.slice(at + value.length).trimStart().startsWith("{");
    let text = value;
    if (isAfterCode) text = HOLE + text;
    if (isBeforeCode) text += HOLE;
    return textWithPlaces(text, HOLE);
  });
}

function rustStrings(raw) {
  const strings = [];
  for (const match of raw.matchAll(RUST_TOKENS)) {
    const isString = match[2] !== undefined || match[3] !== undefined;
    if (!isString) continue;
    let value = match[2];
    if (value === undefined) value = match[3].replace(/\\(.)/g, "$1");
    const written = value.replaceAll("{{", "{").replaceAll("}}", "}");
    strings.push(textWithPlaces(written, SERVER_PLACE));
  }
  return strings;
}

function sourceTexts(path, raw, source) {
  if (CATALOGUE.test(path)) return source.strings.map(({ value }) => textWithPlaces(value, CATALOGUE_PLACE));
  const isTestBuild = ONLY_IN_TESTS.some((folder) => folder.test(path));
  if (isTestBuild) {
    const strings = [...source.strings, ...source.attributes].map(({ value }) => textWithPlaces(value, "…"));
    return [...strings, ...markupTexts(source, raw)];
  }
  const labels = source.strings.filter(({ before }) => LABELS.test(before));
  return labels.map(({ value }) => textWithPlaces(value, CATALOGUE_PLACE));
}

function standsAlone(piece, texts) {
  return texts.some((text) => holds(text, piece));
}

/** Texts side by side with a sign of the markup between them, as `harbor-cafe.example.com · US · en`. */
function standsInParts(piece, texts, signs) {
  for (const sign of signs) {
    const parts = piece.split(` ${sign} `);
    if (parts.length > 1 && parts.every((part) => standsAlone(part, texts))) return true;
  }
  return false;
}

function stands(piece, texts, signs) {
  return standsAlone(piece, texts) || standsInParts(piece, texts, signs);
}

function isBrowserTest(path, waiting) {
  return BROWSER_TESTS.test(path) && !waiting.has(path);
}

/** The texts of the app and of the server, and the signs its markup writes between texts. */
function readAppTexts(files, read) {
  const texts = [];
  const signs = new Set();
  for (const path of files.filter((file) => WEB_SOURCES.test(file) && !UNIT_TESTS.test(file))) {
    const raw = read(path);
    const source = readSource(raw, path.endsWith(".tsx"));
    texts.push(...sourceTexts(path, raw, source));
    for (const { value } of source.texts) if (SIGN.test(value)) signs.add(value);
  }
  for (const path of files.filter((file) => SERVER.test(file))) texts.push(...rustStrings(read(path)));
  return { texts, signs };
}

/** What the tests look for, and the rest of their strings: data they made themselves. Titles are neither. */
function readTests(paths, read) {
  const lookedFor = [];
  const data = [];
  for (const path of paths) {
    const raw = read(path);
    const { strings } = readSource(raw, false);
    for (const string of strings) {
      if (looksFor(string)) lookedFor.push({ path, raw, ...string });
      else if (!TITLE.test(string.before)) data.push(textWithPlaces(string.value, "…"));
    }
  }
  return { lookedFor, data };
}

/** The words of a template between its `${…}`, each looked for on its own; any other string whole. */
function writtenPieces({ raw, value, at }) {
  const written = spaced(value);
  const isTemplate = raw[at] === "`";
  if (!isTemplate) return [written];
  return written
    .split("…")
    .map((piece) => piece.trim())
    .filter(Boolean);
}

function check(root) {
  const files = filesOf(root);
  const waiting = new Set(waitingTests(root).map(({ file }) => file));
  const read = (path) => readFileSync(join(root, path), "utf8");
  const { texts, signs } = readAppTexts(files, read);
  const { lookedFor, data } = readTests(files.filter((file) => isBrowserTest(file, waiting)), read);
  const known = [...texts, ...data];
  const problems = [];
  for (const found of lookedFor) {
    const isKnown = writtenPieces(found).every((piece) => stands(piece, known, signs));
    if (isKnown) continue;
    const place = `${found.path}:${lineAt(found.raw, found.at)}`;
    problems.push(`${place}: "${found.value}" is looked for, and no catalogue holds it`);
  }
  const count = lookedFor.length;
  return { problems, summary: `${count} texts the browser tests look for stand in a catalogue or in their own data` };
}

const catalogue = (entries) => ({
  "packages/shell/src/texts/en.ts": `export default ${JSON.stringify(entries)};\n`,
});
const spec = (body, path = "apps/app/tests/e2e/frame.spec.ts") => ({
  [path]: `import { expect, test } from './browser.ts';\ntest('the frame', async ({ page }) => {\n${body}\n});\n`,
});
const entries = { loading: "Loading projects…", owned: "{owner}’s workspace", alone: "You’re working without an account." };
const feature = {
  "packages/features/words/src/index.ts": "export const wordsFeature = defineFeature({ labels: { en: { words: 'Words' } } });\n",
};
const stand = {
  "apps/app/tests/stand-in/projects.ts": "export const cafe = { name: 'Harbor Cafe', domain: 'harbor-cafe.example.com' };\n",
};
const heading = {
  "packages/shell/src/heading.tsx": "export const Line = (props) => <p>{props.domain} <span>·</span> {props.name}</p>;\n",
};
const server = { "crates/web/src/refusal.rs": 'fn refuse(name: &str) -> String { format!("No project named {name}.") }\n' };
const UNKNOWN = /no catalogue holds it/;

const planted = [
  {
    name: "texts of catalogues, labels, data, the server and test builds",
    files: {
      ...catalogue(entries),
      ...feature,
      ...stand,
      ...server,
      ...heading,
      "packages/features/fixture/src/card.tsx": "export const Card = (props) => <p>A card of {props.name}</p>;\n",
      ...spec(`
  await expect(page.getByText('Loading projects…')).toBeVisible();
  await expect(page.getByText("Loading projects")).toBeVisible();
  await page.getByRole('heading', { level: 2, name: 'Mara’s workspace' }).click();
  await expect(page.getByRole('navigation')).toHaveText(['Words', 'Harbor Cafe']);
  await expect(page.getByRole('alert')).toContainText('No project named Green Bikes.');
  await expect(page.locator('p').filter({ hasText: 'A card of Harbor Cafe' })).toBeVisible();
  await expect(page.getByRole('status')).toHaveText(\`You’re working \${'without'} an account.\`);
  await expect(page.getByRole('heading')).toContainText('harbor-cafe.example.com · Harbor Cafe');
`),
      "apps/app/e2e/browser/later.spec.ts": "// Waits for spec 029.\nawait page.getByText('Somewhere far').click();\n",
    },
  },
  {
    name: "three dots for the ellipsis of a catalogue",
    files: { ...catalogue(entries), ...spec("await expect(page.getByText('Loading projects...')).toBeVisible();") },
    expect: UNKNOWN,
  },
  {
    name: "a straight apostrophe for a curly one",
    files: { ...catalogue(entries), ...spec("await expect(page.getByRole('status')).toHaveText(\"You're working without an account.\");") },
    expect: UNKNOWN,
  },
  {
    name: "the name of a button that no catalogue has",
    files: { ...catalogue(entries), ...spec("await page.getByRole('button', { name: 'Save project' }).click();") },
    expect: UNKNOWN,
  },
  {
    name: "a label of a feature with another case",
    files: { ...catalogue(entries), ...feature, ...spec("await page.getByRole('link', { name: 'words' }).click();") },
    expect: UNKNOWN,
  },
  {
    name: "a test title is no text of the app",
    files: { ...catalogue(entries), ...spec("test('shows Loading', async () => {});\nawait page.getByText('shows Loading').click();") },
    expect: UNKNOWN,
  },
  {
    name: "one of a list of texts",
    files: { ...catalogue(entries), ...feature, ...spec("await expect(page.getByRole('list')).toHaveText(['Words', 'Notes']);") },
    expect: UNKNOWN,
  },
  {
    name: "texts side by side, one of them nowhere",
    files: { ...stand, ...heading, ...spec("await expect(page.getByRole('heading')).toHaveText('Harbor Cafe · Lighthouse');") },
    expect: UNKNOWN,
  },
  {
    name: "a test that runs in the folder of the server tests",
    files: { ...catalogue(entries), ...spec("await page.getByLabel('Name of the sender').fill('Mara');", "apps/app/e2e/mail.spec.mjs") },
    expect: UNKNOWN,
  },
];

await runGuard({ name: "spec strings", check, planted });
