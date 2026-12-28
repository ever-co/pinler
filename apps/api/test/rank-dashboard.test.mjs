import test from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { projects, runs } from '../dist/schema.js';

test('organic dashboard dates original receipts, keeps distinct live samples and addresses the first stored evidence', async t => {
  const token = randomBytes(32).toString('hex');
  process.env.PINLER_API_KEYS = JSON.stringify({ ranktest: token });
  process.env.PINLER_DATA_DIR = 'memory://';
  if (process.env.PINLER_TEST_RANK_POSTGRES) process.env.DATABASE_URL = process.env.PINLER_TEST_RANK_POSTGRES;
  else delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const db = app.get(ResearchDatabase).db;
  const [project] = await db.insert(projects).values({ tenant: 'ranktest', name: 'Stored rank evidence',
    domain: 'example.org', market: 'US', language: 'en' }).returning();
  const when = days => new Date(Date.now() - days * 86400000);
  const stamp = when(2).toISOString();
  async function save(day, keyword, details, value = 4, status = 'completed', providerId = 'serpapi') {
    const id = randomUUID();
    await db.insert(runs).values({ id, projectId: project.id, series: 'c'.repeat(64), createdAt: when(day),
      providerId, capability: 'rank', status, input: { keyword },
      observations: [{ kind: 'supplier', label: 'Source', value: 'Archived' }, { kind: 'rank', label: keyword, value, details }] });
    return id;
  }
  await save(3, 'guide', { supplierSearchId: 'first', observedAt: when(3).toISOString() }, 2);
  const freshId = await save(2, 'guide', { supplierSearchId: 'new', observedAt: stamp, state: 'not in returned results', returned: 8 }, null);
  await save(1, 'guide', { supplierSearchId: 'new', observedAt: stamp, state: 'not in returned results', returned: 8 }, null);
  await save(0, 'guide', { supplierSearchId: 'first', observedAt: when(3).toISOString() }, 2);
  await save(0, 'guide', {}, 1, 'failed');
  await save(40, 'old cached', { supplierSearchId: 'older' });
  await save(1, 'old cached', { supplierSearchId: 'older' });
  await save(1, 'old source timestamp', { observedAt: when(40).toISOString() });
  await save(1, 'future source timestamp', { observedAt: when(-2).toISOString() });
  await save(2, 'independent', {}, null);
  await save(1, 'independent', {}, null);
  const legacyDate = stamp.replace('T',' ').replace('Z',' +00:00');
  const dfsId = await save(1, 'vendor date', { taskId: 'task', datetime: legacyDate }, 7, 'completed', 'dataforseo');
  await save(0, 'vendor date', { taskId: 'task', datetime: legacyDate }, 7, 'completed', 'dataforseo');
  await save(1, 'invalid date', { observedAt: '2025-02-30T24:69:00Z' }, -2);
  await save(1, 'fraction', { state: 'found' }, 2.5);
  await save(1, 'oversized', { state: 'found' }, 2147483648);
  const response = await fetch((await app.getUrl()) + '/v1/projects/' + project.id + '/dashboard?days=7',
    { headers: { authorization: 'Bearer ' + token } });
  assert.equal(response.status, 200);
  const { organicRanks: rows, runCounts } = await response.json();
  const find = keyword => rows.find(row => row.keyword === keyword);
  assert.equal(find('old cached'), undefined);
  assert.equal(find('old source timestamp'), undefined);
  assert.equal(find('future source timestamp'), undefined);
  assert.equal(find('guide').samples, 2);
  assert.equal(find('guide').rankedSamples, 1);
  assert.equal(find('guide').bestPosition, 2);
  assert.equal(find('guide').latestPosition, null);
  assert.deepEqual(find('guide').latestEvidence, { runId: freshId, index: 1, returned: 8, status: 'outside-observed',
    dateSource: 'supplier', observedAt: stamp });
  assert.equal(find('independent').samples, 2);
  assert.equal(find('independent').latestEvidence.dateSource, 'run');
  assert.equal(find('vendor date').samples, 1);
  assert.equal(find('vendor date').latestEvidence.observedAt, stamp);
  assert.equal(find('vendor date').latestEvidence.runId, dfsId);
  assert.equal(find('invalid date').rankedSamples, 0);
  assert.equal(find('invalid date').latestEvidence.dateSource, 'run');
  for (const keyword of ['fraction', 'oversized']) {
    assert.equal(find(keyword).bestPosition, null);
    assert.equal(find(keyword).latestEvidence.status, 'found-without-position');
  }
  assert.equal(runCounts.failed, 1);
});
