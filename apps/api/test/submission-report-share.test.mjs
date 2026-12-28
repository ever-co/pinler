import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { createApp } from '../dist/app.js';

const directory = (slug, name) => ({ schemaVersion: 1, revision: 1, id: 'directory:' + slug, kind: 'directory', name,
  url: 'https://' + slug + '.example.com', topics: ['research tools'], accepts: ['saas'], method: 'web-form',
  automation: 'prepared', form: { url: 'https://' + slug + '.example.com/submit' }, policy: { generatedText: 'allowed' },
  verifiedAt: '2026-12-07', staleAfterDays: 365 });
const finder = directory('research-finder', 'Research Finder');
const index = directory('tool-index', 'Tool Index');

test('a read-only link shows the submissions report until it is replaced or revoked', { timeout: 120000 }, async t => {
  const alpha = randomBytes(32).toString('hex');
  const beta = randomBytes(32).toString('hex');
  const folder = mkdtempSync(join(tmpdir(), 'pinler-share-'));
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
  async function call(method, path, body, authorization = 'Bearer ' + alpha) {
    const headers = { 'content-type': 'application/json' };
    if (authorization) headers.authorization = authorization;
    const response = await fetch(origin + path, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, cache: response.headers.get('cache-control'), body: await response.json() };
  }
  const project = (await call('POST', '/projects', { name: 'Research desk', domain: 'research-desk.example.com' })).body;
  const path = '/projects/' + project.id;
  const share = path + '/submissions/report/share';
  const shared = (token, query = '', id = project.id) => call('GET', '/shared/submission-reports/' + id + query, undefined,
    'Bearer ' + token);

  const early = await call('POST', share, {});
  assert.equal(early.status, 404);
  assert.equal(early.body.message, 'Save the product profile before sharing its report.');
  assert.equal((await call('PUT', path + '/profile', { name: 'Research desk', kind: 'saas', summary: 'Tracks research evidence.',
    description: 'A hosted research tracker for small teams.', websiteUrl: 'https://research-desk.example.com',
    pricing: 'freemium', openSource: false, categories: ['research'] })).status, 200);
  for (const destinationId of [finder.id, index.id]) {
    assert.equal((await call('POST', path + '/submissions', { destinationId })).status, 201);
  }
  assert.deepEqual((await call('GET', share)).body, { shared: false, expiresAt: null });
  assert.equal((await call('POST', share, { hours: 0 })).status, 400);
  assert.equal((await call('POST', share, { hours: 721 })).status, 400);
  assert.equal((await call('POST', share, {}, 'Bearer ' + beta)).status, 404);

  const before = Date.now();
  const issued = await call('POST', share, {});
  assert.equal(issued.status, 201);
  assert.equal(issued.cache, 'private, no-store');
  assert.match(issued.body.token, /^pssr_[A-Za-z0-9_-]{43}$/);
  const week = new Date(issued.body.expiresAt).getTime() - before;
  assert.ok(week >= 168 * 3_600_000 && week < 168 * 3_600_000 + 60_000, 'the link lasts a week by default');
  assert.deepEqual((await call('GET', share)).body, { shared: true, expiresAt: issued.body.expiresAt });

  const unsigned = await call('GET', '/shared/submission-reports/' + project.id, undefined, null);
  assert.equal(unsigned.status, 404);
  assert.equal(unsigned.body.message, 'Shared report is unavailable.');
  assert.equal((await shared('pssr_' + randomBytes(32).toString('base64url'))).status, 404);
  assert.equal((await shared(issued.body.token, '', randomUUID())).status, 404);
  const report = await shared(issued.body.token);
  assert.equal(report.status, 200);
  assert.equal(report.cache, 'private, no-store');
  assert.deepEqual(report.body.product, { name: 'Research desk', kind: 'saas', summary: 'Tracks research evidence.' });
  assert.equal(report.body.expiresAt, issued.body.expiresAt);
  assert.deepEqual(report.body.entries.map(entry => [entry.destination, entry.state]),
    [['Research Finder', 'draft'], ['Tool Index', 'draft']]);
  assert.deepEqual(report.body.ownSite, { site: 'research-desk.example.com', firstSentAt: null, before: null,
    latest: { referringDomains: null, monthlyVisits: null } }, 'the shared report carries the product site figures');
  assert.deepEqual((await shared(issued.body.token, '?limit=1&offset=1')).body.entries.map(entry => entry.destination), ['Tool Index']);

  const replaced = await call('POST', share, { hours: 24 });
  assert.equal((await shared(issued.body.token)).status, 404, 'a new link replaces the old one');
  assert.equal((await shared(replaced.body.token)).status, 200);
  assert.deepEqual((await call('DELETE', share)).body, { shared: false, expiresAt: null });
  assert.equal((await shared(replaced.body.token)).status, 404);
  assert.deepEqual((await call('GET', share)).body, { shared: false, expiresAt: null });
});
