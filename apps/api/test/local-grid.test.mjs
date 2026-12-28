import { test } from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { setTimeout as sleep } from 'node:timers/promises';
import { createApp } from '../dist/app.js';

test('grid estimates, quota reservations and idempotent collection use the same validated call plan', { timeout: 90000 }, async t => {
  const tokens = { enough: randomBytes(32).toString('hex'), limited: randomBytes(32).toString('hex') };
  process.env.PINLER_API_KEYS = JSON.stringify(tokens);
  process.env.PINLER_METERED_RUN_LIMITS = JSON.stringify({ enough: 9, limited: 8 });
  process.env.PINLER_DATA_DIR = 'memory://';
  process.env.SEARCHAPI_API_KEY = 'fixture-only';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const nativeFetch = globalThis.fetch.bind(globalThis);
  const calls = [];
  t.mock.method(globalThis, 'fetch', async (target, init) => {
    const url = new URL(target);
    if (url.origin + url.pathname !== 'https://www.searchapi.io/api/v1/search') throw new Error('Unexpected outgoing request.');
    calls.push(url.searchParams.get('ll'));
    assert.equal(new Headers(init.headers).get('Authorization'), 'Bearer fixture-only');
    return Response.json({ search_metadata: { id: 'sample-' + calls.length, status: 'Success' },
      local_results: [{ place_id: 'bike-shop', position: 4 }] });
  });
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const base = (await app.getUrl()) + '/v1';
  async function req(tenant, path, body, requestKey) {
    const headers = { authorization: 'Bearer ' + tokens[tenant], 'content-type': 'application/json' };
    if (requestKey) headers['idempotency-key'] = requestKey;
    const response = await nativeFetch(base + path, { method: body === undefined ? 'GET' : 'POST',
      headers, body: JSON.stringify(body) });
    return { status: response.status, data: await response.json() };
  }
  async function terminal(tenant, path) {
    for (let i = 0; i < 160; i++) {
      const { data } = await req(tenant, path);
      if (['failed', 'completed'].includes(data.status)) return data;
      await sleep(100);
    }
    assert.fail('Run did not reach a terminal state.');
  }
  const run = { providerId: 'searchapi', capability: 'local-grid', input: { placeId: 'bike-shop', keyword: 'bike repairs',
    gridSize: '3x3', latitude: 39.46, longitude: -0.37 } };
  const project = { name: 'Grid fixture', domain: 'example.org', market: 'ES' };
  const limited = '/projects/' + (await req('limited', '/projects', project)).data.id;
  const enough = '/projects/' + (await req('enough', '/projects', project)).data.id;
  const estimate = await req('enough', enough + '/estimates', run);
  assert.equal(estimate.status, 201);
  assert.equal(estimate.data.meteredRuns, 1);
  assert.equal(estimate.data.plannedCalls, 9);
  assert.equal(estimate.data.cost, null);
  assert.equal((await req('enough', enough + '/estimates')).data[0].plannedCalls, 9);
  const invalid = { ...run, input: { ...run.input, gridSize: '10x10' } };
  assert.equal((await req('enough', enough + '/estimates', invalid)).status, 400);
  assert.equal((await req('enough', enough + '/runs', invalid)).status, 400);
  const unfunded = await req('limited', limited + '/runs', run);
  assert.equal((await terminal('limited', limited + '/runs/' + unfunded.data.id)).status, 'failed');
  assert.equal(calls.length, 0);
  assert.equal((await req('limited', '/usage')).data.reservedUnits, 0);
  const attempts = await Promise.all(['grid-first', 'grid-first', 'grid-second'].map(key => req('enough', enough + '/runs', run, key)));
  assert.ok(attempts.every(r => r.status === 202));
  assert.equal(attempts[0].data.id, attempts[1].data.id);
  const ids = [...new Set(attempts.map(r => r.data.id))];
  const measured = await Promise.all(ids.map(id => terminal('enough', enough + '/runs/' + id)));
  assert.deepEqual(measured.map(r => r.status).sort(), ['completed', 'failed']);
  const complete = measured.find(r => r.status === 'completed');
  assert.equal(complete.observations[0].details.attemptedCalls, 9);
  assert.equal(complete.observations[1].details.targetPlaceId, 'bike-shop');
  assert.equal(complete.cost, null);
  assert.equal(calls.length, 9);
  assert.equal(new Set(calls).size, 9);
  const usage = (await req('enough', '/usage')).data;
  assert.deepEqual([usage.meteredRuns, usage.reservedUnits, usage.remaining], [1, 9, 0]);
});
