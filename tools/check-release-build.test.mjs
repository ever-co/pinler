// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { releaseProblems } from './check-release-build.mjs';

/** A build folder with the given pages and scripts. */
function buildWith(t, pages, scripts = {}) {
  const folder = mkdtempSync(join(tmpdir(), 'pinler-release-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  mkdirSync(join(folder, 'assets'));
  if (pages) writeFileSync(join(folder, 'pages.json'), JSON.stringify({ pages: pages.map((path) => ({ path })) }));
  for (const [name, code] of Object.entries(scripts)) writeFileSync(join(folder, 'assets', name), code);
  return folder;
}

test('a release build without the tests passes', (t) => {
  const folder = buildWith(t, ['/projects/new', '/settings/:section'], { 'index.js': 'const a = "/projects/new";' });
  assert.deepEqual(releaseProblems(folder), []);
});

test('a page of the fixture or of the kit is refused', (t) => {
  const folder = buildWith(t, ['/fixture/public', '/kit', '/kitchen']);
  assert.deepEqual(releaseProblems(folder), [
    'pages.json lists /fixture/public, a page of the tests',
    'pages.json lists /kit, a page of the tests',
  ]);
});

test('a script that carries a part of the tests is refused', (t) => {
  const folder = buildWith(t, [], { 'page.js': 'route("/kit/report")', 'card.js': 'id:"fixture-switched"' });
  const problems = releaseProblems(folder).sort();
  assert.deepEqual(problems, [
    'assets/card.js carries "fixture-switched" of the tests',
    'assets/page.js carries "/kit/report" of the tests',
  ]);
});

test('a folder without a page list is no build', (t) => {
  const folder = buildWith(t, undefined);
  assert.match(releaseProblems(folder)[0], /pages\.json is missing/);
});
