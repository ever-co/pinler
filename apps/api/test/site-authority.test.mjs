import test from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { projects, runs } from '../dist/schema.js';

function metric(target, name, value, scale) {
  const details = { scope: 'backlink-index', taskId: 'task', target, metric: name, unit: 'domains' };
  if (scale) details.scale = scale;
  return { kind: 'link-metric', label: name.replaceAll('_', ' '), value, details };
}

test('the dashboard reports the authority of the project site from its backlink measurements', async t => {
  const token = randomBytes(32).toString('hex');
  process.env.PINLER_API_KEYS = JSON.stringify({ authoritytest: token });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const db = app.get(ResearchDatabase).db;
  const [project] = await db.insert(projects).values({ tenant: 'authoritytest', name: 'Authority',
    domain: 'https://www.example.org', market: 'US', language: 'en' }).returning();
  const when = days => new Date(Date.now() - days * 86400000);
  async function save(day, observations) {
    const id = randomUUID();
    await db.insert(runs).values({ id, projectId: project.id, series: 'a'.repeat(64), createdAt: when(day),
      completedAt: when(day), providerId: 'dataforseo', capability: 'backlinks', status: 'completed',
      input: {}, observations });
    return id;
  }
  async function authority() {
    const response = await fetch((await app.getUrl()) + '/v1/projects/' + project.id + '/dashboard',
      { headers: { authorization: 'Bearer ' + token } });
    assert.equal(response.status, 200);
    return (await response.json()).authority;
  }

  assert.equal(await authority(), null);

  const oldest = await save(90, [metric('example.org', 'referring_domains', 40)]);
  const earlier = await save(60, [metric('example.org', 'referring_domains', 50), metric('example.org', 'rank', 210, [0, 1000])]);
  const latest = await save(10, [metric('example.org', 'referring_domains', 65), metric('example.org', 'rank', 240, [0, 1000])]);
  await save(1, [metric('competitor.example', 'referring_domains', 900), metric('competitor.example', 'rank', 700, [0, 1000])]);

  const reading = await authority();
  assert.equal(reading.site, 'example.org');
  assert.equal(reading.latest.runId, latest);
  assert.equal(reading.latest.rank, 240);
  assert.deepEqual(reading.latest.rankScale, [0, 1000]);
  assert.equal(reading.latest.referringDomains, 65);
  assert.equal(reading.previous.runId, earlier);
  assert.deepEqual(reading.change, { rank: 30, referringDomains: 15 });

  await db.delete(runs).where((await import('drizzle-orm')).eq(runs.id, latest));
  const withoutRank = await authority();
  assert.equal(withoutRank.latest.runId, earlier);
  assert.equal(withoutRank.previous.runId, oldest);
  assert.equal(withoutRank.previous.rank, null);
  assert.deepEqual(withoutRank.change, { rank: null, referringDomains: 10 });
});
