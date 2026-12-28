import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { estimates } from '../dist/schema.js';

test('answer estimates, reservations and supplier receipts distinguish continuations from archive reads', { timeout: 90_000 }, async t => {
  const tokens = { limited: randomBytes(32).toString('hex'), normal: randomBytes(32).toString('hex') };
  process.env.PINLER_API_KEYS = JSON.stringify(tokens);
  process.env.PINLER_METERED_RUN_LIMITS = JSON.stringify({ limited: 1, normal: 8 });
  process.env.PINLER_DATA_DIR = 'memory://';
  process.env.SERPAPI_KEY = 'fixture-only';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const http = globalThis.fetch.bind(globalThis);
  const received = [];
  const responses = [];
  t.mock.method(globalThis, 'fetch', async target => {
    const url = new URL(target);
    assert.equal(url.origin, 'https://serpapi.com');
    received.push(url.pathname === '/search.json' ? url.searchParams.get('engine') : url.pathname);
    const body = responses.shift();
    assert.ok(body, 'Unexpected supplier call');
    return Response.json(body);
  });

  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const base = (await app.getUrl()) + '/v1';
  async function api(tenant, path, body, key) {
    const headers = { authorization: 'Bearer ' + tokens[tenant], 'content-type': 'application/json' };
    if (key) headers['idempotency-key'] = key;
    const res = await http(base + path, { headers, method: body ? 'POST' : 'GET', body: JSON.stringify(body) });
    return { data: await res.json(), status: res.status };
  }
  const paths = {};
  for (const tenant of Object.keys(tokens)) {
    const project = await api(tenant, '/projects', { name: 'Answer receipts', domain: 'example.org' });
    paths[tenant] = '/projects/' + project.data.id;
  }
  const overview = { providerId: 'serpapi', capability: 'answers', input: { prompt: 'Who is cited?', engine: 'google_ai_overview' } };
  const mode = { ...overview, input: { ...overview.input, engine: 'google_ai_mode' } };
  const db = app.get(ResearchDatabase).db;
  const [historical] = await db.insert(estimates).values({ projectId: paths.normal.split('/').at(-1),
    providerId: 'serpapi', capability: 'answers', meteredRuns: 1, series: 'legacy', plannedCalls: null }).returning();
  for (const [request, expected] of [[overview, 2], [mode, 1]]) {
    const estimate = await api('normal', paths.normal + '/estimates', request);
    assert.deepEqual([estimate.status, estimate.data.plannedCalls, estimate.data.meteredRuns, estimate.data.cost], [201, expected, 1, null]);
  }
  const history = (await api('normal', paths.normal + '/estimates')).data;
  assert.equal(history.find(row => row.id === historical.id).plannedCalls, null);
  assert.equal((await api('normal', '/usage')).data.reservedUnits, 0);

  async function run(tenant, request, key) {
    const path = paths[tenant] + '/runs';
    const start = await api(tenant, path, request, key);
    assert.equal(start.status, 202);
    for (let i = 0; i < 120; i++) {
      const { data } = await api(tenant, path + '/' + start.data.id);
      if (data.status === 'failed' || data.status === 'completed') {
        const replay = await api(tenant, path, request, key);
        assert.deepEqual([replay.data.id, replay.data.status], [data.id, data.status]);
        return data;
      }
      await sleep(100);
    }
    assert.fail('Answer run did not reach a terminal state');
  }
  const denied = await run('limited', overview, 'denied-overview');
  assert.equal(denied.status, 'failed');
  assert.match(denied.error, /No provider call was made/);
  assert.equal((await api('limited', '/usage')).data.reservedUnits, 0);
  assert.deepEqual(received, []);

  const archiveId = 'a'.repeat(24);
  const meta = { search_metadata: { id: archiveId, status: 'Success' } };
  const inline = { reconstructed_markdown: 'An observed answer.', page_token: 'unused' };
  const token = { page_token: 'continue', text_blocks: [] };
  const cases = [
    { key: 'one-mode', tenant: 'limited', request: mode, payloads: [{ ...meta, text_blocks: [{ snippet: 'Observed.' }] }],
      expectedCalls: ['google_ai_mode'], kind: 'answer' },
    { key: 'inline', payloads: [{ ...meta, ai_overview: inline }], expectedCalls: ['google'], kind: 'answer' },
    { key: 'absent', payloads: [meta], expectedCalls: ['google'], kind: 'answer-availability' },
    { key: 'continued', payloads: [{ ...meta, ai_overview: token }, { search_metadata: { id: archiveId, status: 'Processing' } },
      { ...meta, ai_overview: { text_blocks: [{ snippet: 'Collected from the archive.' }] } }],
      expectedCalls: ['google', 'google_ai_overview', '/searches/' + archiveId + '.json'], kind: 'answer' },
    { key: 'supplier-failure', payloads: [{ ...meta, ai_overview: token }, { error: 'fixture continuation failure' }],
      expectedCalls: ['google', 'google_ai_overview'], kind: null },
  ];
  for (const { tenant = 'normal', request = overview, key, payloads, expectedCalls, kind } of cases) {
    const planned = request === mode ? 1 : 2;
    const before = (await api(tenant, '/usage')).data;
    const start = received.length;
    responses.push(...payloads);
    const result = await run(tenant, request, key);
    assert.deepEqual(received.slice(start), expectedCalls);
    assert.equal(responses.length, 0);
    assert.equal(result.cost, null);
    if (kind) {
      assert.equal(result.status, 'completed');
      assert.ok(result.observations.some(o => o.kind === kind));
      const receipt = result.observations.find(o => o.kind === 'collection-receipt');
      const archives = expectedCalls.filter(call => call.startsWith('/searches/')).length;
      const actual = expectedCalls.length - archives;
      assert.deepEqual([receipt.details.plannedCalls, receipt.details.attemptedCalls, receipt.details.searchSubmissions,
        receipt.details.archiveReads, receipt.value], [planned, actual, actual, archives, actual + archives]);
    } else {
      assert.equal(result.status, 'failed');
      assert.deepEqual(result.observations, []);
    }
    const after = (await api(tenant, '/usage')).data;
    assert.deepEqual([after.reservedUnits - before.reservedUnits, after.meteredRuns - before.meteredRuns], [planned, 1]);
  }
});
