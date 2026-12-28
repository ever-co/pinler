import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { submissions } from '../dist/schema.js';

const directory = (slug, name) => ({ schemaVersion: 1, revision: 1, id: 'directory:' + slug, kind: 'directory', name,
  url: 'https://' + slug + '.example.com', topics: ['research tools'], accepts: ['saas'], method: 'web-form',
  automation: 'prepared', form: { url: 'https://' + slug + '.example.com/submit' }, policy: { generatedText: 'allowed' },
  verifiedAt: '2026-12-07', staleAfterDays: 365 });
const finder = directory('research-finder', 'Research Finder');
const index = directory('tool-index', 'Tool Index');

test('a public badge counts the live listings and shows the evidence until it is replaced or turned off', { timeout: 120000 }, async t => {
  const alpha = randomBytes(32).toString('hex');
  const beta = randomBytes(32).toString('hex');
  const folder = mkdtempSync(join(tmpdir(), 'pinler-badge-'));
  const files = [finder, index].map(playbook => {
    const file = join(folder, playbook.name + '.json');
    writeFileSync(file, JSON.stringify(playbook));
    return file;
  });
  process.env.PINLER_DESTINATION_FILES = files.join(',');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.PINLER_DB_DRIVER;
  delete process.env.DATABASE_URL;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    rmSync(folder, { recursive: true, force: true });
    delete process.env.PINLER_DESTINATION_FILES;
  });
  await app.listen(0, '127.0.0.1');
  const origin = (await app.getUrl()) + '/v1';
  async function call(method, path, body, key = alpha) {
    const response = await fetch(origin + path, { method, headers: { 'content-type': 'application/json', authorization: 'Bearer ' + key },
      body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, body: await response.json() };
  }
  // A README host and a stranger's browser send no credential.
  const open = path => fetch(origin + '/shared/listing-badges/' + path);
  const project = (await call('POST', '/projects', { name: 'Research desk', domain: 'research-desk.example.com' })).body;
  const path = '/projects/' + project.id;
  const badge = path + '/submissions/badge';
  const off = { enabled: false, badgeId: null, createdAt: null };

  const early = await call('POST', badge);
  assert.equal(early.status, 404);
  assert.equal(early.body.message, 'Save the product profile before turning on its badge.');
  const saved = await call('PUT', path + '/profile', { name: 'Research desk', kind: 'saas', summary: 'Tracks research evidence.',
    description: 'A hosted research tracker for small teams.', websiteUrl: 'https://research-desk.example.com',
    pricing: 'freemium', openSource: false, categories: ['research'] });
  assert.equal(saved.status, 200);
  for (const destinationId of [finder.id, index.id]) {
    assert.equal((await call('POST', path + '/submissions', { destinationId })).status, 201);
  }
  assert.deepEqual(await call('GET', badge), { status: 200, body: off }, 'a badge is off until someone turns it on');
  for (const method of ['GET', 'POST', 'DELETE']) {
    assert.equal((await call(method, badge, undefined, beta)).status, 404, method + ' from another workspace');
  }

  const enabled = await call('POST', badge);
  assert.equal(enabled.status, 201);
  const { badgeId } = enabled.body;
  assert.match(badgeId, /^plb_[A-Za-z0-9_-]{22}$/);
  assert.deepEqual((await call('GET', badge)).body, enabled.body);
  const profile = (await call('GET', path + '/profile')).body;
  assert.deepEqual(Object.keys(profile).filter(key => key.startsWith('listingBadge')), []);

  const empty = await open(badgeId + '/badge.svg');
  assert.equal(empty.status, 200);
  assert.equal(empty.headers.get('content-type'), 'image/svg+xml; charset=utf-8');
  assert.equal(empty.headers.get('cache-control'), 'public, max-age=3600');
  assert.match(await empty.text(), /<title>Not listed on any site yet<\/title>/);

  const listing = 'https://research-finder.example.com/tools/research-desk';
  await app.get(ResearchDatabase).db.update(submissions).set({ state: 'listed', receipt: { kind: 'listing', url: listing } })
    .where(eq(submissions.destinationId, finder.id));
  assert.match(await (await open(badgeId + '/badge.svg')).text(), /<title>Listed on 1 site<\/title>/);
  const evidence = await open(badgeId);
  assert.equal(evidence.headers.get('cache-control'), 'no-store');
  const shown = await evidence.json();
  assert.deepEqual([shown.product, shown.listed],
    [{ name: 'Research desk', kind: 'saas', summary: 'Tracks research evidence.' }, 1]);
  assert.deepEqual(shown.entries.map(entry => [entry.destination, entry.address]), [['Research Finder', listing]],
    'the draft for the other destination stays private');
  assert.deepEqual(Object.keys(shown.entries[0]).sort(),
    ['address', 'destination', 'destinationKind', 'lastCheckedAt', 'listedSince']);

  const replaced = (await call('POST', badge)).body;
  assert.notEqual(replaced.badgeId, badgeId);
  for (const gone of [badgeId, badgeId + '/badge.svg', 'plb_' + 'a'.repeat(22), 'anything']) {
    const response = await open(gone);
    assert.equal(response.status, 404, gone);
    assert.equal((await response.json()).message, 'Listing badge is unavailable.');
  }
  assert.equal((await open(replaced.badgeId)).status, 200);
  assert.deepEqual(await call('DELETE', badge), { status: 200, body: off });
  assert.equal((await open(replaced.badgeId + '/badge.svg')).status, 404);
  assert.deepEqual((await call('GET', badge)).body, off);
});
