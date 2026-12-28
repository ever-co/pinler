// SPDX-License-Identifier: Apache-2.0
// What others link to stays where it is: the product, the website, install commands and bookmarks name these addresses.
// A page that moves leaves a redirect, and its line stays here.
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import test from 'node:test';
import { addressProblem, builtPages, publicBuild } from './output.mjs';

const pinned = JSON.parse(readFileSync(new URL('addresses.json', import.meta.url), 'utf8'));
const pages = builtPages();
const problemsOf = (addresses) => addresses.map((one) => addressProblem(pages, one)).filter(Boolean);

test('every pinned address, anchor and file of the public docs is served', () => {
  assert.equal(pinned.pages.length, 30);
  assert.equal(pinned.anchors.length, 17);
  assert.deepEqual(problemsOf([...pinned.pages, ...pinned.anchors]), []);
  assert.deepEqual(pinned.files.filter((file) => !existsSync(join(publicBuild, file))), []);
});

test('a page and an anchor that are gone are found', () => {
  assert.deepEqual(problemsOf(['no-such-page/']), ['no-such-page/ opens no page']);
  assert.deepEqual(problemsOf(['planning/#no-such-place']), ['planning/#no-such-place names no place on its page']);
});

test('every link within the docs opens a page, a place on a page or a file', () => {
  const broken = pages.flatMap((page) => {
    const inside = page.links.filter((link) => /^\/(?!\/)/.test(link));
    return problemsOf([...new Set(inside)]).map((problem) => `${page.file}: ${problem}`);
  });
  assert.deepEqual(broken, []);
});

test('every page offers the ways into an account at its foot', () => {
  const doors = ['', '?mode=signup', '?provider=ever-id'].map((end) => `https://app.pinler.com/account/sign-in${end}`);
  const without = pages.filter((page) => !doors.every((door) => page.links.includes(door)));
  assert.deepEqual(without.map((page) => page.file), []);
});
