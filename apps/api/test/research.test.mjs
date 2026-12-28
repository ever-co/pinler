import { test } from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { ResearchWorker } from '../dist/worker.service.js';
import { schedules } from '../dist/schema.js';
import { eq } from 'drizzle-orm';
import { registerProvider } from '@ever-pinler/providers';
import { parse } from 'yaml';

test('tenant-scoped HTTP research, replay, briefs, recurring checks and restart', { timeout: 120000 }, async t => {
  const dataDir = await mkdtemp(join(tmpdir(), 'pinler-api-'));
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_METERED_RUN_LIMITS = JSON.stringify({ '*': 2, alpha: 1 });
  let supplierExecutions = 0;
  registerProvider({ id: 'usage-verification', name: 'Test counter', version: 1, configured: () => true,
    operations: { measure: { description: 'Record one metered measurement.', fields: [], metered: true } },
    async run() { supplierExecutions++; return { observations: [], recommendations: [], cost: { amount: 0.03, currency: 'USD' } }; } });
  process.env.PINLER_DATA_DIR = dataDir;
  // This test owns an isolated, embedded database and must never connect to the operator's database.
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  let app;
  let origin;
  async function start() {
    app = await createApp();
    await app.listen(0, '127.0.0.1');
    origin = await app.getUrl();
  }
  t.after(async () => {
    if (app) await app.close();
    await rm(dataDir, { recursive: true, force: true });
  });
  await start();
  const contract = parse(await (await fetch(origin + '/openapi.yaml')).text());
  const described = Object.entries(contract.paths).flatMap(([path, methods]) => Object.keys(methods)
    .filter(method => ['get','post','put','patch','delete'].includes(method)).map(method => method + ' ' + path)).sort();
  const mounted = app.getHttpAdapter().getInstance().router.stack.filter(layer => layer.route)
    .flatMap(layer => Object.keys(layer.route.methods).map(method => method + ' ' +
      layer.route.path.replace(/:([a-zA-Z]+)/g, '{$1}'))).sort();
  assert.deepEqual(described, mounted);
  async function request(method, path, body, token = alpha, extra = {}) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json', ...extra },
      body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, body: await response.json() };
  }
  assert.equal((await request('GET', '/providers', undefined, 'invalid')).status, 401);
  assert.equal((await request('POST', '/projects', { name: 'a', domain: 'bad' })).status, 400);
  const project = await request('POST', '/projects', { name: 'Research', domain: 'example.com', market: 'ES' });
  assert.equal(project.status, 201);
  assert.equal(project.body.tenant, undefined);
  const path = '/projects/' + project.body.id;
  assert.equal((await request('GET', path, undefined, beta)).status, 404);
  assert.deepEqual((await request('GET', '/projects', undefined, beta)).body, []);
  const audit = { providerId: 'page-audit', capability: 'audit', input: {
    html: '<html><head><title>Example</title><script type="application/ld+json">{"@context":"https://schema.org","@type":"Article","headline":"Guide"}</script></head><body>Mapped research</body></html>',
    url: 'https://example.com/', pageRule: 'structured-page-evidence' } };
  assert.equal((await request('POST', path + '/runs', { ...audit, providerId: 'missing' })).status, 400);
  const headers = { 'idempotency-key': 'audit-1' };
  const [first, replay] = await Promise.all([
    request('POST', path + '/runs', audit, alpha, headers), request('POST', path + '/runs', audit, alpha, headers),
  ]);
  assert.equal(first.status, 202);
  assert.equal(replay.body.id, first.body.id);
  const revised = { ...audit, input: { ...audit.input, html: audit.input.html.replace('Mapped', 'Updated') } };
  assert.equal((await request('POST', path + '/runs', revised, alpha, headers)).status, 409);
  async function completed(id) {
    const end = Date.now() + 20000;
    let run;
    do {
      run = (await request('GET', path + '/runs/' + id)).body;
      if (run.status === 'completed' || run.status === 'failed') break;
      await sleep(150);
    } while (Date.now() < end);
    assert.equal(run.status, 'completed', JSON.stringify(run.error));
    return run;
  }
  const run = await completed(first.body.id);
  assert.ok(run.observations.length > 0);
  assert.ok(run.recommendations.length > 0);
  assert.equal((await request('GET', path + '/runs/' + run.id, undefined, beta)).status, 404);
  const revisedRun = await completed((await request('POST', path + '/runs', revised)).body.id);
  assert.equal(revisedRun.series, run.series);
  assert.equal((await request('GET', path + '/runs/' + revisedRun.id + '/compare/' + run.id)).status, 200);
  const brief = await request('POST', path + '/briefs', { runId: run.id });
  assert.equal(brief.status, 201);
  assert.deepEqual(brief.body.recommendations, run.recommendations);
  const articleAction = brief.body.recommendations.find((item) => item.title === 'Review Article datePublished');
  const articleEvidence = run.observations[articleAction.evidence[0]];
  assert.equal(articleEvidence.url, 'https://example.com/');
  assert.deepEqual([articleEvidence.details.block, articleEvidence.details.nodePointer, articleEvidence.details.property,
    articleEvidence.details.state, articleEvidence.details.method], [1, '', 'datePublished', 'absent on node', 'snapshot']);
  assert.equal((await request('POST', path + '/briefs', { runId: run.id })).body.id, brief.body.id);
  assert.equal((await request('GET', path + '/briefs', undefined, beta)).status, 404);
  const plan = (await request('GET', path + '/actions')).body;
  assert.deepEqual(plan.find((item) => item.runId === run.id && item.title === articleAction.title).evidence,
    articleAction.evidence);
  const action = plan.find(item => item.runId === run.id);
  assert.deepEqual(action.evidence, run.recommendations[action.ordinal].evidence);
  const actionPath = path + '/actions/' + action.id;
  assert.equal((await request('PATCH', actionPath, { status: 'verified' })).status, 409);
  assert.equal((await request('PATCH', actionPath, { priority: 'high', status: 'implemented', owner: 'editorial',
    externalRef: 'pipeline/42' })).body.externalRef, 'pipeline/42');
  assert.equal((await request('PATCH', actionPath, { verificationRunId: run.id, status: 'verified' })).status, 409);
  const identicalRun = await completed((await request('POST', path + '/runs', audit)).body.id);
  assert.equal((await request('PATCH', actionPath, { verificationRunId: identicalRun.id, status: 'verified' })).status, 409);
  assert.equal((await request('PATCH', actionPath, { verificationRunId: revisedRun.id, status: 'verified' })).body.status, 'verified');
  assert.equal((await request('PATCH', actionPath, { status: 'dismissed' }, beta)).status, 404);
  const sample = { providerId: 'answer-evidence', capability: 'answers', input: {
    prompt: 'How is the project referenced?', engine: 'Lab', brand: 'Example', answer: 'Example appears here.' } };
  const watch = await request('POST', path + '/watchlist', { ...sample, name: 'Brand references', kind: 'prompt' });
  assert.equal(watch.status, 201);
  assert.equal((await request('GET', path + '/watchlist')).body[0].id, watch.body.id);
  const imported = await request('POST', path + '/watchlist/' + watch.body.id + '/runs', {});
  await completed(imported.body.id);
  await completed((await request('POST', path + '/watchlist/' + watch.body.id + '/runs', {})).body.id);
  await completed((await request('POST', path + '/runs', { ...sample, input: { ...sample.input,
    answer: 'A buyer asks a question.', citations: ['https://example.com/', 'https://references.example/'].join('\n') } })).body.id);
  const dashboard = await request('GET', path + '/dashboard?days=7');
  assert.equal(dashboard.status, 200);
  assert.equal(dashboard.body.recommendationCounts.verified, 1);
  assert.equal(dashboard.body.runCounts.completed, 6);
  assert.deepEqual(dashboard.body.answerCoverage, [{ providerId: 'answer-evidence', engine: 'Lab', method: 'import',
    samples: 2, noAnswer: 0, mentionKnown: 2, mentioned: 1, citationKnown: 1, cited: 1 }]);
  registerProvider({ id: 'surface-check', name: 'Controlled answer surface', version: 1, configured: () => true,
    operations: { answers: { description: 'Observe a surface', fields: [] } },
    async run() { return { observations: [{ kind: 'answer-availability', label: 'Buyer question', value: null,
      details: { engine: 'Example surface', method: 'search-surface', status: 'no answer returned' } }], recommendations: [] }; } });
  await completed((await request('POST', path + '/runs', { providerId: 'surface-check', capability: 'answers', input: {} })).body.id);
  const coverage = (await request('GET', path + '/dashboard')).body.answerCoverage;
  assert.deepEqual(coverage.find(row => row.providerId === 'surface-check'), {
    providerId: 'surface-check', engine: 'Example surface', method: 'search-surface',
    samples: 0, noAnswer: 1, mentionKnown: 0, mentioned: 0, citationKnown: 0, cited: 0 });
  assert.ok(dashboard.body.citationSources.some(source => source.host === 'example.com' && source.citations === 1));
  assert.equal((await request('GET', path + '/dashboard', undefined, beta)).status, 404);
  assert.equal((await request('GET', path + '/dashboard?days=400')).status, 400);
  const captured = await request('POST', path + '/schedules', { ...audit, intervalMinutes: 30 });
  assert.equal(captured.status, 400);
  const schedule = await request('POST', path + '/schedules', { ...audit, input: { url: 'invalid' }, intervalMinutes: 30 });
  assert.equal(schedule.status, 201);
  const schedulePath = path + '/schedules/' + schedule.body.id;
  assert.equal((await request('PATCH', schedulePath, { enabled: false }, beta)).status, 404);
  assert.equal((await request('PATCH', schedulePath, { enabled: false })).body.enabled, false);
  assert.equal((await request('PATCH', schedulePath, { enabled: true })).body.enabled, true);
  await app.get(ResearchDatabase).db.update(schedules).set({ nextRunAt: new Date(Date.now() - 3600000) })
    .where(eq(schedules.id, schedule.body.id));
  app.get(ResearchWorker).wake();
  let scheduled;
  for (let attempt = 0; attempt < 60; attempt++) {
    const rows = (await request('GET', path + '/runs')).body;
    scheduled = rows.filter(row => row.scheduleId === schedule.body.id);
    if (scheduled[0]?.status === 'failed') break;
    await sleep(100);
  }
  assert.equal(scheduled.length, 1);
  assert.equal(scheduled[0].status, 'failed');
  assert.deepEqual(scheduled[0].observations, []);
  assert.equal((await request('GET', path + '/runs?limit=0')).status, 400);
  const metered = { providerId: 'usage-verification', capability: 'measure', input: {} };
  assert.equal((await request('POST', path + '/estimates', metered)).body.cost, null);
  assert.equal(supplierExecutions, 0);
  assert.equal((await request('GET', '/usage')).body.remaining, 1);
  const scheduledCost = await request('POST', path + '/schedules', { ...metered, intervalMinutes: 30 });
  await completed((await request('POST', path + '/runs', metered)).body.id);
  const estimate = await request('POST', path + '/estimates', metered);
  assert.equal(estimate.status, 201);
  assert.equal(estimate.body.meteredRuns, 1);
  assert.deepEqual(estimate.body.cost, { currency: 'USD', minimum: 0.03, maximum: 0.03, mean: 0.03, samples: 1 });
  assert.equal((await request('GET', path + '/estimates')).body[0].id, estimate.body.id);
  assert.equal((await request('GET', path + '/estimates', undefined, beta)).status, 404);
  await app.get(ResearchDatabase).db.update(schedules).set({ nextRunAt: new Date(Date.now() - 30000) })
    .where(eq(schedules.id, scheduledCost.body.id));
  app.get(ResearchWorker).wake();
  for (let attempt = 0; attempt < 60; attempt++) {
    const denied = (await request('GET', path + '/runs')).body.find(row => row.scheduleId === scheduledCost.body.id);
    if (denied?.status === 'failed') {
      assert.match(denied.error, /monthly metered-run limit/);
      break;
    }
    if (attempt === 59) assert.fail('Scheduled run did not reach the usage limit.');
    await sleep(100);
  }
  assert.equal(supplierExecutions, 1);
  assert.equal((await request('GET', '/usage')).body.meteredRuns, 1);
  assert.equal((await request('GET', '/usage', undefined, beta)).body.remaining, 2);
  await app.close();
  app = undefined;
  await start();
  assert.equal((await request('GET', path)).body.id, project.body.id);
  assert.equal((await request('GET', path + '/briefs')).body[0].id, brief.body.id);
});
