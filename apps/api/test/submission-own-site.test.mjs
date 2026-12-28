import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { runs, submissionEvents } from '../dist/schema.js';

const finder = { schemaVersion: 1, revision: 1, id: 'directory:research-finder', kind: 'directory', name: 'Research Finder',
  url: 'https://research-finder.example.com', topics: ['research tools'], accepts: ['saas'], method: 'web-form',
  automation: 'prepared', form: { url: 'https://research-finder.example.com/submit' }, policy: { generatedText: 'allowed' },
  verifiedAt: '2026-12-07', staleAfterDays: 365 };

test('the summary compares the product site before the first entry went out with its newest figures', { timeout: 120000 }, async t => {
  const alpha = randomBytes(32).toString('hex');
  const beta = randomBytes(32).toString('hex');
  const folder = mkdtempSync(join(tmpdir(), 'pinler-own-site-'));
  const file = join(folder, 'finder.json');
  writeFileSync(file, JSON.stringify(finder));
  process.env.PINLER_DESTINATION_FILES = file;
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
  const db = app.get(ResearchDatabase).db;
  const origin = (await app.getUrl()) + '/v1';
  async function call(method, path, body, key = alpha) {
    const response = await fetch(origin + path, { method, body: body === undefined ? undefined : JSON.stringify(body),
      headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json' } });
    return { status: response.status, body: await response.json() };
  }
  const project = (await call('POST', '/projects', { name: 'Research desk', domain: 'research-desk.example.com' })).body;
  const other = (await call('POST', '/projects', { name: 'Other desk', domain: 'research-desk.example.com' })).body;
  const path = '/projects/' + project.id;
  const profile = { name: 'Research desk', kind: 'saas', summary: 'Tracks research evidence.',
    description: 'A hosted research tracker for small teams.', websiteUrl: 'https://www.research-desk.example.com/start',
    pricing: 'freemium', openSource: false, categories: ['research'] };
  assert.equal((await call('PUT', path + '/profile', profile)).status, 200);
  const ownSite = async () => (await call('GET', path + '/submissions/summary')).body.ownSite;
  const unmeasured = { referringDomains: null, monthlyVisits: null };
  assert.deepEqual(await ownSite(), { site: 'research-desk.example.com', firstSentAt: null, before: null, latest: unmeasured });

  const day = offset => new Date(Date.now() - offset * 86400000);
  const referring = value => ({ kind: 'link-metric', label: 'referring domains', value, details: { metric: 'referring_domains' } });
  const visits = value => ({ kind: 'domain-metric', label: 'etv', value, details: { unit: 'estimated-visits-per-month' } });
  async function measure({ projectId = project.id, age, capability, target, observations, status = 'completed' }) {
    const id = randomUUID();
    await db.insert(runs).values({ id, projectId, createdAt: day(age), series: '4'.repeat(64), providerId: 'dataforseo', capability,
      input: { target }, status, observations });
    return id;
  }
  const readAt = age => day(age).toISOString().slice(0, 10);
  const startAuthority = await measure({ age: 30, capability: 'backlinks', target: undefined, observations: [referring(12)] });
  const startReach = await measure({ age: 25, capability: 'domain', target: 'research-desk.example.com', observations: [visits(100)] });
  await measure({ age: 20, capability: 'backlinks', target: 'research-finder.example.com', observations: [referring(900)] });
  const entry = (await call('POST', path + '/submissions', { destinationId: finder.id })).body;
  const firstSent = day(10);
  await db.insert(submissionEvents).values({ submissionId: entry.id, kind: 'sent', state: 'sent', createdAt: firstSent });
  await db.insert(submissionEvents).values({ submissionId: entry.id, kind: 'sent', state: 'sent', createdAt: day(5) });
  const newest = await measure({ age: 2, capability: 'backlinks', target: 'https://research-desk.example.com/', observations: [referring(30)] });
  await measure({ age: 1, capability: 'backlinks', target: undefined, observations: [referring(999)], status: 'failed' });
  await measure({ projectId: other.id, age: 0, capability: 'backlinks', target: undefined, observations: [referring(5)] });

  const figures = await ownSite();
  assert.equal(figures.firstSentAt, firstSent.toISOString(), 'the first entry that went out starts the comparison');
  assert.deepEqual(figures.before, {
    referringDomains: { value: 12, readAt: readAt(30), runId: startAuthority },
    monthlyVisits: { value: 100, readAt: readAt(25), runId: startReach },
  });
  assert.deepEqual(figures.latest, {
    referringDomains: { value: 30, readAt: readAt(2), runId: newest },
    monthlyVisits: { value: 100, readAt: readAt(25), runId: startReach },
  });

  assert.equal((await call('PUT', path + '/profile', { ...profile, websiteUrl: 'https://elsewhere.example.com' })).status, 200);
  const elsewhere = await ownSite();
  assert.equal(elsewhere.site, 'elsewhere.example.com');
  assert.deepEqual(elsewhere.latest, unmeasured, 'runs without a target measured the project domain, not another product site');
  assert.equal((await call('GET', path + '/submissions/summary', undefined, beta)).status, 404);
});
