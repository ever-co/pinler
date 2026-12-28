// SPDX-License-Identifier: Apache-2.0
// Runs functions of the old code on made-up input and keeps what they answer, for the new code to match.
//
// Each folder beside this file holds a `generate.mjs` whose default export gets the helpers below and writes the files.
// `node tests/golden/generate.mjs [folders]` writes them, `--check` fails when one differs.
import { existsSync } from 'node:fs';
import { mkdir, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire, registerHooks } from 'node:module';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const generator = 'generate.mjs';

// `old('x.js', ['hidden'])` also hands out functions the old file keeps to itself. The file on disk stays as it is.
registerHooks({
  load(url, context, next) {
    const loaded = next(url, context);
    const names = url.startsWith('file:') && new URL(url).searchParams.get('also');
    if (!names) return loaded;
    return { ...loaded, source: String(loaded.source) + '\nexport { ' + names + ' };\n' };
  },
});

// The same numbers for the same seed, so random cases are the same in every run.
export function seeded(seed) {
  let state = seed >>> 0;
  const next = () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = Math.imul(state ^ (state >>> 15), state | 1);
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), mixed | 61);
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4_294_967_296;
  };
  const below = (limit) => Math.floor(next() * limit);
  return { next, below, pick: (list) => list[below(list.length)] };
}

// Pages for functions that read the web: `{ 'https://a.example/': { status, headers, body } }`. Any other address fails.
export function webOf(pages) {
  return async function fetchPage(address) {
    const url = String(address instanceof Request ? address.url : address);
    const page = pages[url];
    if (!page) throw new Error('No page was made up for ' + url);
    const headers = page.headers ?? { 'content-type': 'text/html' };
    return new Response(page.body ?? '', { status: page.status ?? 200, headers });
  };
}

// Runs `act` with the clock standing at `moment`, and with `pages` in place of the web when they are given.
export async function during({ moment, pages }, act) {
  const { Date: RealDate, fetch: realFetch } = globalThis;
  const fixed = moment === undefined ? undefined : RealDate.parse(moment);
  class StandingDate extends RealDate {
    constructor(...values) {
      super(...(values.length ? values : [fixed]));
    }

    static now() {
      return fixed;
    }
  }
  if (fixed !== undefined) globalThis.Date = StandingDate;
  if (pages) globalThis.fetch = webOf(pages);
  try {
    return await act();
  } finally {
    globalThis.Date = RealDate;
    globalThis.fetch = realFetch;
  }
}

// JSON writes half of a pair as \ud83d, which no program that keeps its texts in UTF-8 can read back.
function assertWhole(text, name) {
  const isWhole = text.isWellFormed() && !/(?<!\\)(?:\\\\)*\\ud[89a-f][0-9a-f]{2}/i.test(text);
  if (!isWhole) throw new Error(name + ' holds half a character, which UTF-8 cannot keep.');
}

async function answerOf(run, input) {
  try {
    return { output: await run(...input) };
  } catch (error) {
    return { error: error.message };
  }
}

// Everything the generator of one folder writes, by file name.
export async function generate(folder, oldCode) {
  const files = new Map();
  const file = (name, text) => {
    if (files.has(name)) throw new Error(name + ' is written twice.');
    assertWhole(text, name);
    files.set(name, text);
  };
  const tools = {
    file,
    during,
    webOf,
    seeded,
    old: (path, also = []) => {
      const url = pathToFileURL(join(oldCode, path));
      if (also.length) url.searchParams.set('also', also.join(','));
      return import(url.href);
    },
    // Where a file of the old code is, for one that is read and not run.
    oldPath: (path) => join(oldCode, path),
    // A package in the version the old code at `path` uses.
    oldPackage: (path, name) => createRequire(join(oldCode, path, 'package.json'))(name),
    // One line per case: `input` is the list of values the function gets.
    async cases(name, from, run, inputs) {
      const lines = [];
      for (const input of inputs) lines.push(JSON.stringify({ input, ...(await answerOf(run, input)) }));
      file(name + '.json', '{\n"from": ' + JSON.stringify(from) + ',\n"cases": [\n' + lines.join(',\n') + '\n]\n}\n');
    },
  };
  const { default: writeFiles } = await import(pathToFileURL(join(folder, generator)).href);
  await writeFiles(tools);
  return files;
}

async function keptFiles(folder) {
  const names = (await readdir(folder)).filter((name) => name !== generator);
  const texts = names.map(async (name) => [name, (await readFile(join(folder, name), 'utf8')).replaceAll('\r\n', '\n')]);
  return new Map(await Promise.all(texts));
}

// The names of the files that are not what the old code writes.
export async function drift(folder, oldCode) {
  const wanted = await generate(folder, oldCode);
  const kept = await keptFiles(folder);
  const names = new Set([...wanted.keys(), ...kept.keys()]);
  return [...names].filter((name) => wanted.get(name) !== kept.get(name)).sort();
}

export async function write(folder, oldCode) {
  const wanted = await generate(folder, oldCode);
  for (const name of (await keptFiles(folder)).keys()) {
    if (!wanted.has(name)) await rm(join(folder, name));
  }
  await mkdir(folder, { recursive: true });
  for (const [name, text] of wanted) await writeFile(join(folder, name), text);
  return wanted.size;
}

export async function generatorFolders(root) {
  const entries = await readdir(root, { withFileTypes: true });
  const folders = entries.filter((entry) => entry.isDirectory() && existsSync(join(root, entry.name, generator)));
  return folders.map(({ name }) => name).sort();
}
