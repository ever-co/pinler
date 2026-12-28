// SPDX-License-Identifier: Apache-2.0
// The held edition is built and checked, and nothing of it reaches the public edition or the docs image.
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import test from 'node:test';
import { composeEdition } from '../scripts/compose-edition.mjs';
import { app, heldEdition, publicEdition } from './sidebar.mjs';

const heldOutput = new URL('../build-held/', import.meta.url);
const publicOutput = new URL('../build/', import.meta.url);
const edition = heldEdition();
const publicIds = new Set(publicEdition().pages.map((page) => page.id));
const heldOnly = edition.held.filter((page) => !publicIds.has(page.id));
const read = (url) => readFileSync(url, 'utf8');

test('the held pages compose over the public ones', () => {
  assert.deepEqual(composeEdition(app).problems, []);
});

test('every page of the held edition stands in its sidebar, and every entry has its file', () => {
  const files = edition.pages.map((page) => page.id).sort();
  assert.deepEqual([...edition.ids].sort(), files);
  assert.equal(new Set(edition.ids).size, edition.ids.length, 'a page stands twice in the held sidebar');
});

test('the held edition serves every page, marked as a draft no search engine keeps', () => {
  for (const { route } of edition.pages) {
    const page = read(new URL(route + 'index.html', heldOutput));
    assert.ok(/<h1/.test(page), route);
    assert.ok(/<meta[^>]* name="robots" content="noindex, nofollow"/.test(page), route);
    assert.ok(page.includes('Draft edition, not published'), route);
  }
});

test('the held edition serves the API document of the new server', () => {
  const contract = read(new URL('../../../contracts/openapi/pinler-api.v1.json', import.meta.url));
  assert.equal(read(new URL('openapi.yaml', heldOutput)), contract);
  assert.equal(read(new URL('openapi.json', heldOutput)), contract);
  assert.equal(existsSync(new URL('openapi.json', publicOutput)), false);
});

test('the public edition holds no page of the held edition', () => {
  const sitemap = read(new URL('sitemap.xml', publicOutput));
  const index = read(new URL('search-index.json', publicOutput));
  assert.ok(index.includes('"u":"/answer-visibility/"'), 'the public search index lists its pages by address');
  for (const { route } of heldOnly) {
    assert.equal(existsSync(new URL(route + 'index.html', publicOutput)), false, route);
    assert.ok(!sitemap.includes(`https://docs.pinler.com/${route}`), route);
    assert.ok(!index.includes(`"u":"/${route}`), route);
  }
});

test('the docs image cannot see the held pages', () => {
  const ignored = read(new URL('../Dockerfile.dockerignore', import.meta.url)).split(/\r?\n/);
  for (const folder of ['apps/docs/held', 'apps/docs/.edition', 'apps/docs/build-held']) {
    assert.ok(ignored.includes(folder), folder);
  }
});
