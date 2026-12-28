import test from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { mkdtemp } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { watchlist, schedules, runs } from '../dist/schema.js';

test('research pack preview and concurrent apply preserve project ownership, existing edits and zero runs', async t => {
  const alpha = randomBytes(32).toString('hex'), beta = randomBytes(32).toString('hex');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_DATA_DIR = await mkdtemp(join(tmpdir(), 'pinler-watch-packs-'));
  if (process.env.PINLER_TEST_PACK_POSTGRES) process.env.DATABASE_URL = process.env.PINLER_TEST_PACK_POSTGRES;
  else delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  let app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  let origin = await app.getUrl();
  async function request(path, token = alpha, data) {
    const response = await fetch(origin + '/v1/projects' + path, {
      method: data ? 'POST' : 'GET', headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' },
      body: data && JSON.stringify(data)
    });
    return { status: response.status, body: await response.json() };
  }
  const project = (await request('', alpha, { name: 'Shop', domain: 'shop.example.org', market: 'US', language: 'en' })).body;
  const spanish = (await request('', alpha, { name: 'Tienda', domain: 'es.example.org', market: 'ES', language: 'es-ES' })).body;
  const base = '/' + project.id + '/packs';
  const route = base + '/retail-discovery';
  const preview = (await request(route)).body;
  assert.equal(preview.compatible, true);
  assert.equal(preview.checks.length, 3);
  assert.ok(preview.checks.every(check => check.state === 'new'));
  assert.equal(preview.checks[0].input.keyword, 'shop.example.org return policy');
  assert.equal(preview.checks[2].ready, true);
  assert.match(preview.checks[2].fieldLabels.maxPages, /Maximum pages/);
  assert.equal((await request('/' + project.id + '/watchlist')).body.length, 0);
  assert.equal((await request(route, beta)).status, 404);
  assert.equal((await request(route + '/apply', beta, { revision: 1 })).status, 404);
  assert.equal((await request(base + '/missing')).status, 404);
  assert.equal((await request(route + '/apply', alpha, { revision: 2 })).status, 409);
  assert.equal((await request(route + '/apply', alpha, {})).status, 400);
  assert.equal((await request(base + '/search-es/apply', alpha, { revision: 1 })).status, 409);
  const payload = await Promise.all([1, 2].map(() => request(route + '/apply', alpha, { revision: 1 })));
  assert.deepEqual(payload.map(r => r.status), [200,200]);
  assert.deepEqual(payload.map(r => r.body.created).sort(), [0,3]);
  const db = app.get(ResearchDatabase).db;
  await db.update(watchlist).set({ name: 'Analyst version' }).where(eq(watchlist.id, preview.checks[0].id));
  const replay = (await request(route + '/apply', alpha, { revision: 1 })).body;
  assert.equal(replay.created, 0);
  assert.deepEqual(replay.checks.map(row => row.state), ['different','saved','saved']);
  assert.ok((await request('/' + project.id + '/watchlist')).body.some(row => row.name === 'Analyst version'));
  const regional = (await request('/' + spanish.id + '/packs/search-es/apply', alpha, { revision: 1 })).body;
  assert.equal(regional.created, 2);
  assert.match(regional.checks[0].input.keyword, /es\.example\.org opiniones/);
  assert.equal((await db.select().from(schedules)).length, 0);
  assert.equal((await db.select().from(runs)).length, 0);
  await app.close();
  app = await createApp();
  await app.listen(0, '127.0.0.1');
  origin = await app.getUrl();
  assert.equal((await request(route + '/apply', alpha, { revision: 1 })).body.created, 0);
  assert.equal((await request('/' + project.id + '/watchlist')).body.length, 3);
});
