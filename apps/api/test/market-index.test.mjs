import test from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { setTimeout as wait } from 'node:timers/promises';
import { createApp } from '../dist/app.js';

test('market index runs estimate one call, retain source and history evidence, and isolate stored research', { timeout: 60000 }, async t => {
  const keys = { analyst: randomBytes(32).toString('hex'), separate: randomBytes(32).toString('hex') };
  Object.assign(process.env, { PINLER_API_KEYS: JSON.stringify(keys), PINLER_DATA_DIR: 'memory://',
    PINLER_METERED_RUN_LIMITS: JSON.stringify({ analyst: 2 }), DATAFORSEO_LOGIN: 'test-only', DATAFORSEO_PASSWORD: 'test-only' });
  delete process.env.DATABASE_URL; delete process.env.PINLER_DB_DRIVER;
  const local = globalThis.fetch.bind(globalThis), submitted = [];
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    assert.equal(new URL(url).origin, 'https://api.dataforseo.com');
    const [body] = JSON.parse(init.body), path = new URL(url).pathname;
    submitted.push(path);
    const data = path.endsWith('/target_metrics/live') ? { aggregated_metrics: { sources_domain: [
      { key: 'publisher.example', mentions: 7, ai_search_volume: 14 } ] } } : { items_count: 1, items: [
      { year: 2025, month: 10, metrics: { mentions: 4, ai_search_volume: 9 } } ] };
    return Response.json({ status_code: 20000, tasks: [{ id: 'task-' + submitted.length,
      status_code: 20000, cost: 0.011, data: body, result: [data] }] });
  });
  const app = await createApp(); await app.listen(0, '127.0.0.1'); t.after(() => app.close());
  const api = await app.getUrl() + '/v1';
  const request = (path, method = 'GET', body, key = keys.analyst, requestKey = undefined) => local(api + path, {
    method, headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json', ...(requestKey && { 'idempotency-key': requestKey }) },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const project = await (await request('/projects', 'POST', { name: 'Index evidence', domain: 'publisher.example', market: 'US', language: 'en' })).json();
  for (const [domain, market, language, invalid] of [
    ['publisher.example', 'FR', 'fr', { platform: 'chat_gpt' }],
    ['a'.repeat(40) + '.' + 'b'.repeat(30) + '.example', 'US', 'en', {}],
  ]) {
    const sibling = await (await request('/projects', 'POST', { name: 'Preflight fixture', domain, market, language })).json();
    const body = { providerId: 'dataforseo', capability: 'market-history', input: invalid };
    for (const action of ['estimates', 'runs', 'schedules']) {
      const submittedBody = action === 'schedules' ? { ...body, intervalMinutes: 60 } : body;
      assert.equal((await request('/projects/' + sibling.id + '/' + action, 'POST', submittedBody)).status, 400, action);
    }
  }
  assert.equal((await (await request('/usage')).json()).reservedUnits, 0);
  assert.equal(submitted.length, 0);
  const base = '/projects/' + project.id;
  for (const [capability, input, kind, label, number] of [
    ['market-sources', { keyword: 'storage' }, 'market-source-domain', 'publisher.example', 7],
    ['market-history', { target: 'publisher.example', dateTo: '2025-12-31' }, 'market-mention-month', '2025-10', 4],
  ]) {
    const body = { providerId: 'dataforseo', capability, input };
    const estimate = await request(base + '/estimates', 'POST', body); assert.equal(estimate.status, 201);
    assert.equal((await estimate.json()).plannedCalls, 1);
    const first = await request(base + '/runs', 'POST', body, keys.analyst, capability); assert.equal(first.status, 202);
    const { id } = await first.json(), runPath = base + '/runs/' + id;
    let done;
    for (let n = 0; n < 150; n++) {
      done = await (await request(runPath)).json(); if (['completed', 'failed'].includes(done.status)) break;
      await wait(100);
    }
    assert.equal(done.status, 'completed', done.error); assert.equal(done.cost.amount, 0.011);
    assert.deepEqual(done.observations.slice(0,1).map(o => [o.kind,o.label,o.value]), [[kind,label,number]]);
    assert.equal(done.observations.at(-1).details.attemptedCalls, 1);
    if (capability === 'market-sources') assert.deepEqual(done.recommendations[0].evidence, [0]);
    const again = await request(base + '/runs', 'POST', body, keys.analyst, capability);
    assert.equal((await again.json()).id, id);
    assert.equal((await request(runPath, 'GET', undefined, keys.separate)).status, 404);
  }
  const usage = await (await request('/usage')).json();
  assert.deepEqual([usage.meteredRuns, usage.reservedUnits, usage.remaining], [2, 2, 0]);
  assert.deepEqual(submitted, ['/v3/ai_optimization/llm_mentions/target_metrics/live','/v3/ai_optimization/llm_mentions/historical/live']);
});
