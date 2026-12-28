import assert from 'node:assert/strict';
import { readFile, access } from 'node:fs/promises';
import test from 'node:test';
import { publicEdition } from './sidebar.mjs';

const output = new URL('../build/', import.meta.url);
const edition = publicEdition();

test('every page file stands in the sidebar, and every sidebar entry has its file', () => {
  const files = edition.pages.map((page) => page.id).sort();
  assert.deepEqual([...edition.ids].sort(), files);
  assert.equal(new Set(edition.ids).size, edition.ids.length, 'a page stands twice in the sidebar');
});

test('ships source-matched API reference, canonical routes and a local search index', async () => {
  const source = await readFile(new URL('../../api/openapi.yaml', import.meta.url), 'utf8');
  assert.equal(await readFile(new URL('openapi.yaml', output), 'utf8'), source);
  for (const { route } of edition.pages) {
    const page = await readFile(new URL(route + 'index.html', output), 'utf8');
    assert.ok(page.includes('https://docs.pinler.com/' + route), route);
    assert.ok(/<h1/.test(page), route);
    assert.ok(!/<meta[^>]* name="robots"/.test(page), route);
  }
  for (const asset of ['robots.txt', 'sitemap.xml', '404.html']) await access(new URL(asset, output));
  const skill = await readFile(new URL('../../../packages/agent-skill/skills/pinler/SKILL.md', import.meta.url), 'utf8');
  assert.equal(await readFile(new URL('skills/pinler/SKILL.md', output), 'utf8'), skill);
  const index = await readFile(new URL('search-index.json', output), 'utf8');
  assert.ok(index.includes('answer-visibility'));
});
