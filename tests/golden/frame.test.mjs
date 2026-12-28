// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { drift, during, generate, seeded, write } from './frame.mjs';

// A made-up old program and a generator for it.
async function madeUp(t, generator) {
  const root = await mkdtemp(join(tmpdir(), 'pinler-golden-'));
  t.after(() => rm(root, { recursive: true, force: true }));
  const folder = join(root, 'module');
  await mkdir(folder);
  await writeFile(join(root, 'old.mjs'), 'const twice = (value) => value * 2;\nexport const half = (value) => value / 2;\n');
  await writeFile(join(folder, 'generate.mjs'), 'export default async function generate({ old, oldPath, cases, file, during }) {\n' + generator + '\n}\n');
  return { root, folder };
}

const doubles = "const { half, twice } = await old('old.mjs', ['twice']);\n"
  + "await cases('numbers', ['old.mjs'], (value) => [half(value), twice(value)], [[4], [5]]);";

test('keeps what exported and hidden functions answer', async (t) => {
  const { root, folder } = await madeUp(t, doubles);
  assert.equal(await write(folder, root), 1);
  const { from, cases } = JSON.parse(await readFile(join(folder, 'numbers.json'), 'utf8'));
  assert.deepEqual(from, ['old.mjs']);
  assert.deepEqual(cases, [{ input: [4], output: [2, 8] }, { input: [5], output: [2.5, 10] }]);
});

test('names a file that was changed, one that is gone and one nobody writes', async (t) => {
  const { root, folder } = await madeUp(t, doubles + "\nfile('a.txt', 'a');\nfile('b.txt', 'b');");
  await write(folder, root);
  assert.deepEqual(await drift(folder, root), []);
  await writeFile(join(folder, 'a.txt'), 'changed');
  await rm(join(folder, 'b.txt'));
  await writeFile(join(folder, 'c.txt'), 'c');
  assert.deepEqual(await drift(folder, root), ['a.txt', 'b.txt', 'c.txt']);
});

test('reads a file of the old code that is no program', async (t) => {
  const { root, folder } = await madeUp(t, "file('copy.txt', await (await import('node:fs/promises')).readFile(oldPath('old.mjs'), 'utf8'));");
  const files = await generate(folder, root);
  assert.equal(files.get('copy.txt'), await readFile(join(root, 'old.mjs'), 'utf8'));
});

test('keeps the message of a function that refuses its input', async (t) => {
  const { root, folder } = await madeUp(t, "await cases('refusals', [], (text) => new URL(text).host, [['nowhere']]);");
  const files = await generate(folder, root);
  assert.deepEqual(JSON.parse(files.get('refusals.json')).cases, [{ input: ['nowhere'], error: 'Invalid URL' }]);
});

test('refuses a text that ends in half a character', async (t) => {
  const { root, folder } = await madeUp(t, "await cases('halves', [], (text) => text.slice(0, 1), [['😀']]);");
  await assert.rejects(generate(folder, root), /holds half a character/);
});

test('a function reads made-up pages at a moment that stands still', async () => {
  const pages = { 'https://a.example/': { body: 'Hello' } };
  const read = async () => [new Date().toISOString(), Date.now(), await (await fetch('https://a.example/')).text()];
  const moment = '2026-01-05T09:00:00.000Z';
  assert.deepEqual(await during({ moment, pages }, read), [moment, Date.parse(moment), 'Hello']);
  await assert.rejects(during({ pages }, () => fetch('https://b.example/')), /No page was made up for https:\/\/b\.example\//);
  assert.notEqual(new Date().toISOString(), moment);
});

test('random cases are the same for the same seed', () => {
  const draw = (seed) => {
    const random = seeded(seed);
    return Array.from({ length: 5 }, () => random.below(1000));
  };
  assert.deepEqual(draw(7), draw(7));
  assert.notDeepEqual(draw(7), draw(8));
});
