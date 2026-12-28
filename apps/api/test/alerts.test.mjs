import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { mkdtemp, readFile, readdir } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { setTimeout as wait } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { AlertWorker } from '../dist/alert-worker.js';
import { researchAlerts, schedules } from '../dist/schema.js';

test(
  'rules deliver observed changes and failures with tenant grants, durable retries and project evidence',
  { timeout: 90000 },
  async (t) => {
    const tokens = { main: randomBytes(32).toString('hex'), other: randomBytes(32).toString('hex') };
    process.env.PINLER_API_KEYS = JSON.stringify(tokens);
    process.env.PINLER_DATA_DIR = 'memory://';
    if (process.env.PINLER_ALERT_TEST_DATABASE_URL)
      process.env.DATABASE_URL = process.env.PINLER_ALERT_TEST_DATABASE_URL;
    else {
      delete process.env.DATABASE_URL;
      delete process.env.PINLER_DB_DRIVER;
    }
    const dir = await mkdtemp(path.join(tmpdir(), 'pinler-alerts-'));
    process.env.PINLER_ALERT_SINK_MODULES = process.env.PINLER_ALERT_TEST_SINK_MODULE ?? fileURLToPath(
      new URL('../../../packages/plugins/alert-file/index.mjs', import.meta.url),
    );
    process.env.PINLER_ALERT_SINK_GRANTS = JSON.stringify({ main: ['local-file'] });
    process.env.PINLER_ALERT_FILE_DIR = dir;
    process.env.SERPAPI_KEY = 'fixture-only';
    const nativeFetch = globalThis.fetch;
    const observed = [
      { p: 3, t: 1, id: 'a' },
      { p: 7, t: 2, id: 'b' },
      { p: 8, t: 3, id: 'b' },
      { p: 0, t: 4, id: 'c' },
      { p: 2, t: 5, id: 'd' },
    ];
    let searches = 0;
    t.mock.method(globalThis, 'fetch', async (url) => {
      const dest = new URL(url);
      assert.equal(dest.origin + dest.pathname, 'https://serpapi.com/search.json');
      if (dest.searchParams.get('q') === 'Fail') throw new Error('fixture failure');
      const { p, t, id } = observed[searches++];
      return Response.json({
        search_metadata: { id, created_at: '2026-08-0' + t + ' 12:00:00 UTC' },
        organic_results: p ? [{ position: p, link: 'https://example.org/', title: 'Example' }] : [],
      });
    });
    const app = await createApp();
    t.after(() => app.close());
    await app.listen(0, '127.0.0.1');
    const base = (await app.getUrl()) + '/v1';
    const db = app.get(ResearchDatabase).db;
    const worker = app.get(AlertWorker);
    // Every drain below runs through wake(): the worker's own interval would race the sink and environment changes.
    await worker.beforeApplicationShutdown();
    async function api(tenant, route, body, key) {
      const response = await nativeFetch(base + route, {
        method: body === undefined ? 'GET' : 'POST',
        headers: {
          authorization: 'Bearer ' + tokens[tenant],
          'content-type': 'application/json',
          ...(key ? { 'idempotency-key': key } : {}),
        },
        body: JSON.stringify(body),
      });
      return { status: response.status, data: await response.json() };
    }
    const make = async (tenant) =>
      (
        await api(tenant, '/projects', {
          domain: 'example.org',
          name: 'Alert fixture',
          market: 'US',
          language: 'en',
        })
      ).data.id;
    const id = await make('main'),
      peer = await make('main'),
      other = await make('other');
    const project = '/projects/' + id;
    const get = async (route, body, key) => (await api('main', project + route, body, key)).data;
    async function finish(keyword, key) {
      const payload = { providerId: 'serpapi', capability: 'rank', input: { keyword } };
      const run = await get('/runs', payload, key);
      for (let i = 0; i < 150; i++) {
        const actual = await get('/runs/' + run.id);
        if (['completed', 'failed'].includes(actual.status)) {
          await worker.wake();
          return actual;
        }
        await wait(80);
      }
      assert.fail('Research run did not settle.');
    }
    assert.deepEqual(await get('/alert-rules'), []);
    assert.deepEqual(
      (await api('other', '/projects/' + other + '/alert-sinks')).data.map((x) => x.id),
      ['inbox'],
    );
    assert.equal(
      (
        await api('other', '/projects/' + other + '/alert-rules', {
          trigger: 'run-failed',
          sinkId: 'local-file',
        })
      ).status,
      400,
    );
    assert.equal((await api('other', project + '/alert-sinks')).status, 404);
    await finish('Fail', 'before-enable');
    const rankRule = { trigger: 'rank-changed', sinkId: 'local-file' };
    const [firstRule, repeatedRule] = await Promise.all([
      get('/alert-rules', rankRule),
      get('/alert-rules', rankRule),
    ]);
    assert.equal(firstRule.id, repeatedRule.id);
    const failRule = await get('/alert-rules', { trigger: 'run-failed', sinkId: 'inbox' });
    const baseline = await finish('Rank', 'rank-first');
    assert.deepEqual(await get('/alerts'), []);
    const current = await finish('Rank', 'rank-change');
    const [move] = await get('/alerts');
    assert.equal(move.previousPosition, 3);
    assert.equal(move.currentPosition, 7);
    assert.equal(move.baselineRunId, baseline.id);
    assert.equal(move.runId, current.id);
    assert.equal(move.delivery, 'delivered');
    assert.equal((await get('/runs/' + move.baselineRunId)).id, baseline.id);
    const location = path.join(dir, id, move.id + '.json');
    const receipt = JSON.parse(await readFile(location, 'utf8'));
    assert.equal(receipt.id, move.id);
    assert.equal(receipt.runId, current.id);
    assert.deepEqual(
      Object.keys(receipt).sort(),
      [
        'baselineRunId',
        'currentPosition',
        'id',
        'observedAt',
        'previousPosition',
        'projectId',
        'runId',
        'trigger',
        'version',
      ].sort(),
    );
    assert.equal((await finish('Rank', 'rank-change')).id, current.id);
    await finish('Rank', 'same-receipt');
    await finish('Rank', 'unknown-position');
    await finish('Rank', 'unknown-baseline');
    assert.equal((await get('/alerts')).length, 1);
    assert.equal(
      (await get('/alerts/' + move.id + '/read', {})).readAt,
      (await get('/alerts/' + move.id + '/read', {})).readAt,
    );
    assert.equal((await api('main', '/projects/' + peer + '/alerts/' + move.id + '/read', {})).status, 404);
    assert.equal((await api('other', project + '/alerts')).status, 404);
    assert.equal(
      (await api('main', '/projects/' + peer + '/alert-rules/' + firstRule.id + '/state', { enabled: false }))
        .status,
      404,
    );
    await get('/alert-rules/' + failRule.id + '/state', { enabled: false });
    await finish('Fail', 'paused');
    assert.equal((await get('/alerts')).length, 1);
    await get('/alert-rules/' + failRule.id + '/state', { enabled: true });
    const failure = await finish('Fail', 'failed-check');
    const failed = (await get('/alerts')).find((a) => a.trigger === 'run-failed');
    assert.equal(failed.runId, failure.id);
    assert.equal(failed.providerId, 'serpapi');
    assert.equal(failed.capability, 'rank');
    assert.equal(failed.scheduleId, null);
    assert.equal(failed.baselineRunId, null);
    assert.equal(failed.sinkId, 'inbox');

    // Simulate a crash after publishing the receipt and before recording success.
    await db
      .update(researchAlerts)
      .set({ delivery: 'delivering', lease: randomUUID(), availableAt: new Date(0) })
      .where(eq(researchAlerts.id, move.id));
    await worker.wake();
    assert.deepEqual(await readdir(path.join(dir, id)), [move.id + '.json']);
    assert.equal((await get('/alerts')).find((a) => a.id === move.id).delivery, 'delivered');
    // A removed grant suppresses delivery. No sink call occurs before a granted manual retry.
    const sinks = app.get((await import('../dist/alert-sinks.js')).AlertSinks);
    const grant = t.mock.method(sinks, 'get', () => undefined);
    await db
      .update(researchAlerts)
      .set({ delivery: 'queued', availableAt: new Date(0) })
      .where(eq(researchAlerts.id, move.id));
    await worker.wake();
    assert.equal((await get('/alerts')).find((a) => a.id === move.id).delivery, 'suppressed');
    assert.equal((await api('main', project + '/alerts/' + move.id + '/retry', {})).status, 409);
    grant.mock.restore();
    await get('/alerts/' + move.id + '/retry', {});
    process.env.PINLER_ALERT_FILE_DIR = 'invalid-relative-directory';
    for (let attempt = 1; attempt <= 3; attempt++) {
      await db.update(researchAlerts).set({ availableAt: new Date(0) }).where(eq(researchAlerts.id, move.id));
      await worker.wake();
      const delivery = (await get('/alerts')).find((a) => a.id === move.id);
      assert.equal(delivery.attempts, attempt);
      assert.equal(delivery.delivery, attempt === 3 ? 'failed' : 'queued');
    }
    process.env.PINLER_ALERT_FILE_DIR = dir;
    await get('/alerts/' + move.id + '/retry', {});
    await worker.wake();
    assert.equal((await get('/alerts')).find((a) => a.id === move.id).delivery, 'delivered');

    const scheduled = await get('/schedules', {
      providerId: 'serpapi', capability: 'rank', input: { keyword: 'Fail' }, intervalMinutes: 15,
    });
    assert.ok(scheduled.id);
    await db.update(schedules).set({ nextRunAt: new Date(Date.now() - 1000) }).where(eq(schedules.id, scheduled.id));
    let scheduledAlert;
    for (let i = 0; i < 100 && !scheduledAlert; i++) {
      await wait(100);
      await worker.wake();
      scheduledAlert = (await get('/alerts')).find((entry) => entry.scheduleId === scheduled.id);
    }
    assert.ok(scheduledAlert);
    assert.equal(scheduledAlert.trigger, 'run-failed');
    assert.equal((await get('/runs/' + scheduledAlert.runId)).scheduleId, scheduled.id);
  },
);
