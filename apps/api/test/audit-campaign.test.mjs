import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import test from 'node:test';
import { eq, sql } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { runs } from '../dist/schema.js';
import { ResearchWorker } from '../dist/worker.service.js';

test('campaign filters recorded scope before paging and compares only retained in-window evidence', async (t) => {
  const alpha = randomBytes(32).toString('hex'), beta = randomBytes(32).toString('hex');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  await app.get(ResearchWorker).beforeApplicationShutdown();
  const origin = (await app.getUrl()) + '/v1/projects';
  async function request(path, token = alpha, body) {
    const response = await fetch(origin + path, {
      method: body ? 'POST' : 'GET', headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' },
      body: body && JSON.stringify(body),
    });
    return { status: response.status, body: await response.json() };
  }
  const projectData = { name: 'Campaign archive', domain: 'example.org' };
  const project = (await request('', alpha, projectData)).body.id;
  const foreign = (await request('', beta, projectData)).body.id;
  const sibling = (await request('', alpha, projectData)).body.id;
  const db = app.get(ResearchDatabase).db;
  const home = 'https://example.org/';
  const observation = (label, value, url = home) => ({ kind: 'audit', label, value, url });
  const finding = (title, evidence) => ({ title, reason: 'Recorded inspection', evidence });
  function makeRow(day, overrides) {
    return {
      id: randomUUID(), projectId: project, providerId: 'page-audit', capability: 'audit', input: {},
      series: 'recorded', status: 'completed', observations: [], recommendations: [], createdAt: new Date(day), ...overrides,
    };
  }
  async function save(day, overrides) {
    const row = makeRow(day, overrides);
    await db.insert(runs).values(row);
    return row.id;
  }
  const anchor = await save('2026-03-08', { input: { url: 'https://EXAMPLE.org:443/#campaign', maxPages: '1' } });
  const outside = await save('2026-02-28T23:59:59.999Z', {});
  const before = await save('2026-03-01', {
    observations: [observation('Page title', 'Guide'), observation('Primary headings', 1),
      observation('Meta description', null), observation('Conditional check', 'issue')],
    recommendations: [finding('Add a description', [2]), finding('Review condition', [3])],
  });
  const missed = await save('2026-03-02', { status: 'failed' });
  const after = await save('2026-03-03', {
    observations: [observation('Page title', 'Guide'), observation('Primary headings', 0), observation('Meta description', 'Summary')],
    recommendations: [finding('Add a heading', [1])],
  });
  const disjoint = await save('2026-03-04', {
    observations: [observation('Page title', 'Other', home + 'other')], recommendations: [],
  });
  const empty = await save('2026-03-05', {});
  const running = await save('2026-03-06', { status: 'running' });
  const queued = await save('2026-03-06', { status: 'queued' });
  const foreignAudit = await save('2026-03-01', { projectId: foreign });
  const siblingAudit = await save('2026-03-01', { projectId: sibling });
  const otherProvider = await save('2026-03-01', { providerId: 'another-provider' });
  const ambiguous = await save('2026-03-01', { input: { discovery: 'unrecognized' } });
  const malformed = await save('2026-03-01', { input: { html: null } });
  const noSeries = await save('2026-03-01', { series: '' });
  // Put a matching audit just below 128 different-scope rows within one millisecond.
  const hidden = await save('2026-03-02T05:00:00.000Z', { status: 'failed' });
  await db.update(runs).set({ createdAt: sql`'2026-03-02 05:00:00.000801+00'::timestamptz` }).where(eq(runs.id, hidden));
  const other = Array.from({ length: 128 }, () => makeRow('2026-03-02', {
    input: { maxPages: 2 }, createdAt: sql`'2026-03-02 05:00:00.000950+00'::timestamptz`,
  }));
  await db.insert(runs).values(other);
  const root = '/' + project + '/audit-campaign';
  const url = root + '?anchorRunId=' + anchor;
  const interval = '&from=2026-03-01&to=2026-03-06';
  const full = await request(url + interval);
  assert.equal(full.status, 200);
  assert.deepEqual(full.body.scope, { startUrl: home, discovery: 'links', pageLimit: 1, sitemapUrl: null, series: 'recorded' });
  assert.equal(full.body.anchorRunId, anchor);
  assert.deepEqual(full.body.items.map(row => row.runId), [...[queued, running].sort().reverse(), empty, disjoint, after, hidden, missed, before]);
  assert.equal(full.body.hasMore, false);
  const rows = Object.fromEntries(full.body.items.map(row => [row.runId, row]));
  for (const id of [queued, running, missed]) {
    assert.equal(rows[id].coverage, 'unavailable');
    assert.equal(rows[id].findingCount, null);
    assert.equal(rows[id].inspectedPages, null);
    assert.equal(rows[id].comparison, null);
  }
  assert.equal(rows[before].comparison, null);
  assert.equal(rows[before].coverage, 'unreported');
  assert.equal(rows[before].findingCount, 2);
  assert.equal(rows[before].inspectedPages, 1);
  assert.equal(rows[after].createdAt, '2026-03-03T00:00:00.000Z');
  assert.deepEqual(rows[after].comparison, { baselineRunId: before, comparablePages: 1, newlyReported: 1, noLongerReported: 1, unknown: 1 });
  assert.deepEqual(rows[disjoint].comparison, { baselineRunId: after, comparablePages: 0, newlyReported: null, noLongerReported: null, unknown: 1 });
  assert.deepEqual(rows[empty].comparison, { baselineRunId: disjoint, comparablePages: 0, newlyReported: null, noLongerReported: null, unknown: null });
  assert.equal(rows[empty].inspectedPages, null);
  const page = (await request(url + interval + '&limit=1&offset=4')).body;
  assert.equal(page.hasMore, true);
  assert.deepEqual(page.items, [rows[after]]);
  assert.deepEqual((await request(url + interval + '&offset=99')).body.items, []);
  assert.equal((await request(url + '&from=2026-03-03&to=2026-03-03')).body.items[0].comparison, null);
  assert.equal((await request(url + '&to=2026-03-01')).body.items[0].comparison.baselineRunId, outside);
  for (const id of [foreignAudit, siblingAudit, otherProvider, randomUUID()]) {
    assert.equal((await request(root + '?anchorRunId=' + id)).status, 404);
  }
  assert.equal((await request(url, beta)).status, 404);
  for (const id of [ambiguous, malformed, noSeries]) assert.equal((await request(root + '?anchorRunId=' + id)).status, 409);
  for (const bad of [root, root + '?anchorRunId=bad', url + '&from=2026-02-30', url + '&from=2026-03-04&to=2026-03-01', url + '&limit=51', url + '&offset=-1']) {
    assert.equal((await request(bad)).status, 400);
  }
});
