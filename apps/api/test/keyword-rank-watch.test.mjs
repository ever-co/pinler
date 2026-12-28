import test from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { projects, runs, schedules, watchlist } from '../dist/schema.js';

test('rank watches resolve owned keyword evidence and preserve compatible targeting without executing', async t => {
  const token = randomBytes(32).toString('hex');
  const otherToken = randomBytes(32).toString('hex');
  process.env.PINLER_API_KEYS = JSON.stringify({ owner: token, other: otherToken });
  process.env.PINLER_DATA_DIR = 'memory://';
  if (process.env.PINLER_TEST_KEYWORD_WATCH_POSTGRES) process.env.DATABASE_URL = process.env.PINLER_TEST_KEYWORD_WATCH_POSTGRES;
  else delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  for (const env of ['SERPAPI_KEY', 'SEARCHAPI_API_KEY', 'DATAFORSEO_LOGIN', 'DATAFORSEO_PASSWORD'])
    process.env[env] = 'offline-fixture';
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  const db = app.get(ResearchDatabase).db;
  const [project, sibling] = await db.insert(projects).values(['Original', 'Sibling'].map(name =>
    ({ name, tenant: 'owner', domain: 'example.org', market: 'US', language: 'en' }))).returning();
  const keyword = 'Café  démo + tools';
  const [source, local] = await db.insert(runs).values([
    { providerId: 'searchapi', input: { keyword: 'seed' }, observations: [
      { kind: 'source', label: 'Seed', value: 'archived' },
      { kind: 'keyword-suggestion', label: keyword, value: null, details: { country: 'CA', language: 'en' } },
      { kind: 'keyword', label: '', value: 0 }, { kind: 'keyword', label: {}, value: null },
      { kind: 'keyword', label: 'mismatch', value: null, details: { language: 'fr' } },
    ] },
    { providerId: 'dataforseo', input: { keyword: 'seed', locationCode: 21137 }, observations: [
      { kind: 'keyword', label: 'local discovery', value: 0 }
    ] },
  ].map(row => ({ ...row, projectId: project.id, status: 'completed', capability: 'keywords', series: 's'.repeat(64) }))).returning();
  const path = (id, i, p = project) => '/v1/projects/' + p.id + '/runs/' + id + '/observations/' + i + '/rank-watch';
  const call = (route, body, key = token) => fetch(origin + route, { method: body ? 'POST' : 'GET',
    headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json' }, body: body && JSON.stringify(body) });
  const selection = { providerId: 'serpapi', device: 'mobile' };
  const draft = await (await call(path(source.id, 1))).json();
  assert.equal(draft.keyword, keyword);
  assert.equal(draft.market, 'CA');
  assert.deepEqual(draft.providers.map(p => p.id), ['serpapi']);
  assert.deepEqual(draft.providers[0].devices, ['desktop', 'mobile']);
  for (const route of [path(source.id, 1, sibling), path(source.id, 25)]) {
    assert.equal((await call(route)).status, 404);
    assert.equal((await call(route, selection)).status, 404);
  }
  assert.equal((await call(path(source.id, 1), undefined, otherToken)).status, 404);
  assert.equal((await call(path(source.id, 1), selection, otherToken)).status, 404);
  for (const i of [0, 2, 3]) assert.equal((await call(path(source.id, i), selection)).status, 400);
  assert.equal((await call(path(source.id, 4), selection)).status, 409);
  for (const invalid of [{ ...selection, device: 'tablet' }, { providerId: 'serpapi' }, { ...selection, keyword: 'tamper' }])
    assert.equal((await call(path(source.id, 1), invalid)).status, 400);
  assert.equal((await call(path(source.id, 1), { ...selection, providerId: 'searchapi' })).status, 409);
  const concurrent = await Promise.all([1, 2].map(() => call(path(source.id, 1), selection)));
  assert.ok(concurrent.every(r => r.status === 201));
  const [first, replay] = await Promise.all(concurrent.map(r => r.json()));
  assert.equal(first.id, replay.id);
  assert.deepEqual(first.input, { keyword, device: 'mobile', country: 'CA' });
  assert.equal(first.sourceRunId, source.id);
  assert.equal(first.sourceObservation, 1);
  const locationDraft = await (await call(path(local.id, 0))).json();
  assert.deepEqual(locationDraft.providers.map(p => p.id), ['dataforseo']);
  const saved = await (await call(path(local.id, 0), { providerId: 'dataforseo', device: 'desktop' })).json();
  assert.deepEqual(saved.input, { keyword: 'local discovery', locationCode: 21137, device: 'desktop' });
  const disabled = await fetch(origin + '/v1/providers/serpapi/settings', {method:'PATCH',
    headers:{authorization:'Bearer ' + token, 'content-type':'application/json'}, body:JSON.stringify({enabled:false})});
  assert.equal(disabled.status, 200);
  assert.deepEqual((await (await call(path(source.id, 1))).json()).providers, []);
  assert.equal((await call(path(source.id, 1), selection)).status, 409);
  await db.update(runs).set({ status: 'failed' }).where(eq(runs.id, source.id));
  assert.equal((await call(path(source.id, 1))).status, 409);
  assert.equal((await db.select().from(runs)).length, 2);
  assert.equal((await db.select().from(schedules)).length, 0);
  assert.equal((await db.select().from(watchlist)).length, 2);
});
