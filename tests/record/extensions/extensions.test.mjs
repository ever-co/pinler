// SPDX-License-Identifier: Apache-2.0
// The recorded supplier answers of the extension points: the stand-in serves each of them, they hold no key, and a
// planted key is found. Reads only files of this repository, so it runs without the old checkout.
import assert from 'node:assert/strict';
import { mkdtemp, readdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { ExchangeBook } from '../../standin/src/exchanges.mjs';
import { differences } from './compare.mjs';
import { scan, scannedFolders } from './key-scan.mjs';
import { recordedSuffix, suppliersFolder, wanted } from './standin.mjs';

async function withFolder(files, use) {
  const folder = await mkdtemp(join(tmpdir(), 'g22-scan-'));
  try {
    for (const [name, value] of Object.entries(files)) await writeFile(join(folder, name), JSON.stringify(value));
    return await use(folder);
  } finally {
    await rm(folder, { recursive: true, force: true });
  }
}

const exchange = (request, answer = { status: 200, json: {} }) => ({ about: 'planted', exchanges: [{ name: 'one', request, answer }] });

test('the recorded answers and golden files of the extension points hold no key', async () => {
  assert.deepEqual(await scan(scannedFolders), []);
});

test('a planted key is found wherever it stands', async () => {
  const planted = {
    'bearer.json': exchange({ url: 'https://api.example.test/v1', headers: { authorization: 'Bearer plain-secret-value' } }),
    'address.json': exchange({ url: 'https://api.example.test/search?q=a&api_key=plain-secret-value' }),
    'prefix.json': { result: 'a key sk-ant-' + 'Q'.repeat(24) + ' in a result' },
    'random.json': exchange({ url: 'https://api.example.test/v1', query: { token: 'k' + '7Hq2Zp9Lm4Xw8Rt1Vb6Nc3Yd5Fg0Js2K' } }),
    'private.json': { note: '-----BEGIN PRIVATE KEY-----' },
  };
  const found = await withFolder(planted, (folder) => scan([folder]));
  for (const name of Object.keys(planted)) assert.ok(found.some((line) => line.startsWith(name)), name + ' was not found');
  const marked = { 'marked.json': exchange({ url: 'https://api.example.test/search?api_key=%3Ckey%3A1%3E', headers: { authorization: 'Bearer <key:1>' } }) };
  assert.deepEqual(await withFolder(marked, (folder) => scan([folder])), []);
});

test('the stand-in files equal what the recorded answers give', async () => {
  const files = await wanted();
  assert.ok(files.size > 0);
  for (const [name, text] of files) {
    const { readFile } = await import('node:fs/promises');
    const kept = (await readFile(join(suppliersFolder, name + recordedSuffix), 'utf8')).replaceAll('\r\n', '\n');
    assert.equal(kept, text, name + ' differs: run node tests/record/extensions/standin.mjs');
  }
});

test('a planted change in one field of a golden result fails and names the field', async () => {
  const { readFile } = await import('node:fs/promises');
  const text = await readFile(join(scannedFolders[1], 'corpus-sitemaps.json'), 'utf8');
  const golden = JSON.parse(text);
  assert.deepEqual(differences(golden, JSON.parse(text)), []);
  const planted = JSON.parse(text);
  planted.cases[5].sitemapPages.output.pages[1] = 'https://shop.example.test/planted';
  assert.deepEqual(differences(golden, planted), ['cases[5].sitemapPages.output.pages[1]']);
  delete planted.cases[5].sitemapPages.output.pages[1];
  planted.cases[0].sitemapPages.output.read = 2;
  assert.deepEqual(differences(golden, planted), ['cases[0].sitemapPages.output.read', 'cases[5].sitemapPages.output.pages[1]']);
});

test('a mark stands for any value and a repeated text for its expansion', () => {
  const golden = { at: '<text:1>', took: '<elapsedMs>', body: { $repeat: 'x', count: 3 } };
  assert.deepEqual(differences(golden, { at: 'Mon, 14 Dec 2026', took: 12, body: 'xxx' }), []);
  assert.deepEqual(differences(golden, { at: 'later', took: 3, body: 'xx' }), ['body']);
});

// A request built from the recorded pattern reaches the recorded answer, in the recorded order.
function requestOf(pattern) {
  const url = new URL(pattern.url.startsWith('/') ? 'http://standin.test' + pattern.url : pattern.url);
  for (const [name, value] of Object.entries(pattern.query ?? {})) url.searchParams.set(name, value);
  const json = pattern.body === undefined ? undefined : JSON.stringify(pattern.body);
  const body = json ?? pattern.bodyIncludes?.join('') ?? '';
  return { method: pattern.method ?? 'GET', url: url.href, headers: {}, body };
}

test('the stand-in serves every recorded answer of every recorded file', async () => {
  let served = 0;
  for (const name of (await wanted()).keys()) {
    const book = new ExchangeBook();
    await book.load([join(suppliersFolder, name + recordedSuffix)]);
    for (const recorded of book.exchanges.slice()) {
      const found = book.take(requestOf(recorded.request));
      assert.equal(found?.name, recorded.name, name + ': ' + recorded.name);
      served += 1;
    }
  }
  assert.ok(served > 0);
});

test('a stand-in that loads the whole supplier folder serves none of the recorded answers', async () => {
  const book = new ExchangeBook();
  await book.load([suppliersFolder]);
  const recordedNames = /^.+ \/ call \d+ \/ request \d+$/;
  assert.deepEqual(book.exchanges.filter((exchange) => recordedNames.test(exchange.name)).map((exchange) => exchange.name), []);
  const shapes = (await readdir(suppliersFolder, { recursive: true })).map((entry) => entry.replaceAll('\\', '/'));
  assert.ok(shapes.some((entry) => entry.endsWith(recordedSuffix)));
});
