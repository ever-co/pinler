import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { siteMetrics, targetSite } from '../dist/destination-metrics.js';
import { projects, runs } from '../dist/schema.js';

function directory(id, url) {
  return { schemaVersion: 1, revision: 1, id, kind: 'directory', name: id, url, description: 'A directory of research tools.',
    topics: ['research'], accepts: ['saas'], method: 'web-form', automation: 'prepared', form: { url: url + '/submit' },
    eligibility: [], requires: [], policy: { generatedText: 'allowed' }, cost: 'free', verifiedAt: '2026-12-07', staleAfterDays: 60 };
}

test('a run target reads as the bare host it measured', () => {
  assert.equal(targetSite('www.Measured.example.com'), 'measured.example.com');
  assert.equal(targetSite('https://measured.example.com/tools?page=2'), 'measured.example.com');
  assert.equal(targetSite('  '), null);
  assert.equal(targetSite(undefined), null);
  assert.equal(targetSite('https://'), null);
});

test('a destination shows the newest authority and reach readings of its own site without changing its score', { timeout: 120000 }, async t => {
  const token = randomBytes(32).toString('hex');
  const folder = mkdtempSync(join(tmpdir(), 'pinler-metrics-'));
  const files = [
    { ...directory('directory:measured-example', 'https://www.measured.example.com'),
      review: { days: 3, source: 'https://www.measured.example.com/submit', readAt: '2026-12-08' } },
    directory('directory:unmeasured-example', 'https://unmeasured.example.com'),
    directory('directory:reach-example', 'https://reach.example.com'),
    { ...directory('github:example-org/awesome-research', 'https://github.com/example-org/awesome-research'), kind: 'curated-list' },
  ].map(playbook => {
    const file = join(folder, playbook.id.replace(/[:/]/g, '-') + '.json');
    writeFileSync(file, JSON.stringify(playbook));
    return file;
  });
  process.env.PINLER_DESTINATION_FILES = files.join(',');
  process.env.PINLER_API_KEYS = JSON.stringify({ research: token });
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
  const values = name => ({ tenant: 'research', name, market: 'US', language: 'en', domain: 'example.org' });
  const [project] = await db.insert(projects).values(values('Measured destinations')).returning();
  const [other] = await db.insert(projects).values(values('Another project')).returning();
  const base = (await app.getUrl()) + '/v1/projects/' + project.id;
  async function call(method, path, body) {
    const response = await fetch(base + path, { method, body: body === undefined ? undefined : JSON.stringify(body),
      headers: { Authorization: 'Bearer ' + token, 'content-type': 'application/json' } });
    return { status: response.status, body: await response.json() };
  }
  const saved = await call('PUT', '/profile', { name: 'Research desk', kind: 'saas', summary: 'Tracks research evidence for a team.',
    description: 'A hosted research tracker.', websiteUrl: 'https://example.org', pricing: 'freemium', openSource: false,
    categories: ['research'] });
  assert.equal(saved.status, 200);
  const ranked = async () => (await call('GET', '/destination-recommendations?limit=200')).body;
  const find = (list, id) => list.find(item => item.destination.id === id);
  const before = await ranked();
  assert.deepEqual(find(before, 'directory:measured-example').siteMetrics,
    { site: 'measured.example.com', referringDomains: null, monthlyVisits: null });
  assert.equal(find(before, 'github:example-org/awesome-research').siteMetrics, null, 'a list on GitHub has no site of its own');
  const reviewed = find(before, 'directory:measured-example');
  assert.deepEqual(reviewed.destination.review, { days: 3, source: 'https://www.measured.example.com/submit', readAt: '2026-12-08' });
  assert.ok(reviewed.reasons.includes('Says it reviews entries within 3 days (read 2026-12-08).'));
  assert.equal(find(before, 'directory:unmeasured-example').destination.review, null, 'a review time is never estimated');

  const day = offset => new Date(Date.now() - offset * 86400000);
  const referring = value => ({ kind: 'link-metric', label: 'referring domains', value, details: { metric: 'referring_domains' } });
  const visits = value => ({ kind: 'domain-metric', label: 'etv', value, details: { unit: 'estimated-visits-per-month' } });
  async function measure({ projectId = project.id, age, capability, target, observations, status = 'completed' }) {
    const id = randomUUID();
    await db.insert(runs).values({ id, projectId, createdAt: day(age), series: '3'.repeat(64), providerId: 'dataforseo', capability,
      input: { target }, status, observations });
    return id;
  }
  await measure({ age: 20, capability: 'backlinks', target: 'measured.example.com', observations: [referring(80)] });
  const newest = await measure({ age: 2, capability: 'backlinks', target: 'www.measured.example.com', observations: [referring(120)] });
  await measure({ age: 1, capability: 'backlinks', target: 'measured.example.com', observations: [referring(999)], status: 'failed' });
  await measure({ projectId: other.id, age: 0, capability: 'backlinks', target: 'measured.example.com', observations: [referring(5)] });
  const reach = await measure({ age: 3, capability: 'domain', target: 'https://measured.example.com/tools',
    observations: [{ kind: 'domain-metric', label: 'count', value: 40 }, visits(3400.5)] });
  await measure({ age: 1, capability: 'domain', target: undefined, observations: [visits(10)] });

  const after = await ranked();
  assert.deepEqual(find(after, 'directory:measured-example').siteMetrics, { site: 'measured.example.com',
    referringDomains: { value: 120, readAt: day(2).toISOString().slice(0, 10), runId: newest },
    monthlyVisits: { value: 3400.5, readAt: day(3).toISOString().slice(0, 10), runId: reach } });
  assert.deepEqual(find(after, 'directory:unmeasured-example').siteMetrics,
    { site: 'unmeasured.example.com', referringDomains: null, monthlyVisits: null });
  for (const item of before) assert.equal(find(after, item.destination.id).score, item.score, 'readings never move the ranking');

  const measuredSite = new Set(['measured.example.com']);
  const earlier = (await siteMetrics(db, project.id, measuredSite, { until: day(10) })).get('measured.example.com');
  assert.equal(earlier.referringDomains.value, 80, 'a reading as it stood on a day leaves out later runs');
  assert.equal(earlier.monthlyVisits, null);
  const ownSite = new Set(['example.org']);
  assert.equal((await siteMetrics(db, project.id, ownSite)).size, 0, 'a run without a target belongs to no destination');
  const own = (await siteMetrics(db, project.id, ownSite, { projectSite: 'example.org' })).get('example.org');
  assert.equal(own.monthlyVisits.value, 10, 'a run without a target measured the project site');
  assert.equal(own.referringDomains, null);
  await measure({ age: 1, capability: 'backlinks', target: 'reach.example.com', observations: [referring(50)] });
  await measure({ age: 1, capability: 'domain', target: 'reach.example.com', observations: [visits(90000)] });
  const ids = async goal => (await call('GET', '/destination-recommendations?limit=200&goal=' + goal)).body.map(item => item.destination.id);
  const authority = await ids('authority');
  assert.deepEqual(authority.slice(0, 2), ['directory:measured-example', 'directory:reach-example']);
  assert.deepEqual((await ids('reach')).slice(0, 2), ['directory:reach-example', 'directory:measured-example']);
  const fitOrder = (await ranked()).map(item => item.destination.id);
  assert.deepEqual(await ids('fit'), fitOrder, 'fit is the order without a goal');
  const unmeasured = fitOrder.filter(id => !['directory:measured-example', 'directory:reach-example'].includes(id));
  assert.deepEqual(authority.slice(2), unmeasured, 'unmeasured destinations keep their fit order after the measured ones');
  assert.equal((await call('GET', '/destination-recommendations?goal=popularity')).status, 400);
});
