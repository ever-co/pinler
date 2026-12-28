import test from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { PGlite } from '@electric-sql/pglite';
import { drizzle } from 'drizzle-orm/pglite';
import { migrate } from 'drizzle-orm/pglite/migrator';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { projects, runs } from '../dist/schema.js';

async function upgradeFixture(dir, dataDir) {
  const source = new URL('../migrations/', import.meta.url);
  const migrationsFolder = join(dir, 'prior-migrations');
  await mkdir(join(migrationsFolder, 'meta'), { recursive: true });
  const journal = JSON.parse(await readFile(new URL('meta/_journal.json', source), 'utf8'));
  journal.entries = journal.entries.filter((entry) => entry.idx < 6);
  assert.equal(journal.entries.at(-1).idx, 5);
  await writeFile(join(migrationsFolder, 'meta', '_journal.json'), JSON.stringify(journal));
  for (const { tag } of journal.entries) {
    await copyFile(new URL(tag + '.sql', source), join(migrationsFolder, tag + '.sql'));
  }
  await mkdir(dataDir);
  const client = new PGlite(dataDir);
  try {
    const db = drizzle(client);
    await migrate(db, { migrationsFolder });
    const [project] = await db
      .insert(projects)
      .values({
        tenant: 'a',
        name: 'Library',
        domain: 'example.org',
        market: 'US',
        language: 'en'
      })
      .returning();
    return project;
  } finally {
    await client.close();
  }
}

test(
  'saved report filters survive restart, isolate project references and reject stale or invalid updates',
  { timeout: 90000 },
  async (t) => {
    const dir = await mkdtemp(join(tmpdir(), 'pinler-saved-view-test-'));
    const a = randomBytes(32).toString('hex'),
      b = randomBytes(32).toString('hex');
    process.env.PINLER_API_KEYS = JSON.stringify({ a, b });
    process.env.PINLER_DATA_DIR = join(dir, 'data');
    delete process.env.DATABASE_URL;
    delete process.env.PINLER_DB_DRIVER;
    let app, origin;
    async function start() {
      app = await createApp();
      await app.listen(0, '127.0.0.1');
      origin = await app.getUrl();
    }
    t.after(async () => {
      if (app) await app.close();
      await rm(dir, { recursive: true, force: true });
    });
    const project = await upgradeFixture(dir, process.env.PINLER_DATA_DIR);
    await start();
    async function req(path, method = 'GET', body, token = a, extra = {}) {
      const response = await fetch(origin + '/v1/projects' + path, {
        method,
        headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json', ...extra },
        body: body === undefined ? undefined : JSON.stringify(body)
      });
      return { status: response.status, data: await response.json() };
    }
    assert.ok((await req('')).data.some((existing) => existing.id === project.id));
    assert.deepEqual((await req('/' + project.id + '/saved-views')).data.items, []);
    const same = (await req('', 'POST', { name: 'Other', domain: 'example.net' })).data;
    const other = (await req('', 'POST', { name: 'Foreign', domain: 'example.net' }, b)).data;
    const path = '/' + project.id + '/saved-views';
    const filters = {
      baselineFrom: '2025-01-01',
      baselineTo: '2025-01-31',
      currentFrom: '2025-02-01',
      currentTo: '2025-02-28',
      offset: 10
    };
    const body = { name: '  Winter visibility  ', report: 'answer-cohorts', filters };
    const key = { 'idempotency-key': 'create-winter' };
    const [one, two] = await Promise.all([req(path, 'POST', body, a, key), req(path, 'POST', body, a, key)]);
    assert.equal(one.status, 201);
    assert.equal(two.data.id, one.data.id);
    assert.equal(one.data.name, 'Winter visibility');
    assert.equal(one.data.requestHash, undefined);
    assert.equal((await req(path, 'POST', { ...body, name: 'Different' }, a, key)).status, 409);
    for (const payload of [
      { ...body, filters: { ...filters, target: 'https://example.org' } },
      { ...body, filters: { ...filters, baselineTo: '2025-01-40' } },
      { ...body, filters: { ...filters, baselineTo: filters.currentFrom } },
      { ...body, filters: { ...filters, baselineFrom: '2022-01-01' } },
      { ...body, filters: {} },
      { ...body, report: 'https://example.org' },
      { ...body, name: ' ' },
      { name: 'Audit', report: 'audit-history', filters: { from: '2025-03-01', to: '2025-02-01' } }
    ])
      assert.equal((await req(path, 'POST', payload)).status, 400);
    const db = app.get(ResearchDatabase).db;
    async function audit(projectId, date, series = 'archive', url) {
      const [r] = await db
        .insert(runs)
        .values({
          projectId,
          providerId: 'page-audit',
          capability: 'audit',
          input: { html: '<title>Archive</title>', url },
          series,
          status: 'completed',
          createdAt: new Date(date)
        })
        .returning({ id: runs.id });
      return r.id;
    }
    const baselineId = await audit(project.id, '2025-01-01'),
      currentId = await audit(project.id, '2025-02-01');
    const foreign = await audit(other.id, '2025-03-01'),
      wrongProject = await audit(same.id, '2025-02-02'),
      wrongSeries = await audit(project.id, '2025-03-10', 'different');
    const auditBody = {
      name: 'Guide changes',
      report: 'audit-history',
      filters: { from: '2025-01-01', baselineId, currentId }
    };
    const pair = await req(path, 'POST', auditBody);
    assert.equal(pair.status, 201);
    assert.equal(pair.data.selections.baseline.id, baselineId);
    for (const target of [foreign, wrongProject])
      assert.equal((await req(path, 'POST', { ...auditBody, filters: { currentId: target } })).status, 404);
    assert.equal(
      (await req(path, 'POST', { ...auditBody, filters: { baselineId, currentId: wrongSeries } })).status,
      400
    );
    const differentScope = await audit(project.id, '2025-03-10', 'archive', 'https://example.org/elsewhere');
    assert.equal(
      (await req(path, 'POST', { ...auditBody, filters: { baselineId, currentId: differentScope } })).status,
      400
    );
    const detail = path + '/' + one.data.id;
    const updates = await Promise.all([
      req(detail, 'PATCH', { revision: 1, name: 'First change' }),
      req(detail, 'PATCH', { revision: 1, name: 'Second change' })
    ]);
    assert.deepEqual(updates.map((v) => v.status).sort(), [200, 409]);
    assert.equal(
      (await req(detail, 'PATCH', { revision: 2, filters: { ...filters, currentTo: '2025-03-31' } })).data.revision,
      3
    );
    assert.equal((await req(detail, 'PATCH', { revision: 3, archived: true })).data.revision, 4);
    assert.equal((await req(path)).data.items.length, 1);
    assert.equal((await req(path + '?state=archived')).data.items[0].id, one.data.id);
    assert.equal((await req(detail, 'PATCH', { revision: 4, archived: null })).status, 400);
    assert.equal((await req('/' + same.id + '/saved-views/' + one.data.id)).status, 404);
    assert.equal((await req(path, 'GET', undefined, b)).status, 404);
    assert.equal((await req(detail, 'PATCH', { revision: 4, name: 'Foreign change' }, b)).status, 404);
    assert.equal((await req(detail, 'DELETE')).status, 404);
    await app.close();
    app = undefined;
    await start();
    const stored = await req(detail);
    assert.equal(stored.data.filters.currentTo, '2025-03-31');
    assert.ok(stored.data.archivedAt);
    assert.equal((await req(path + '/' + pair.data.id)).data.selections.current.id, currentId);
    assert.equal((await req(detail, 'PATCH', { revision: 4, archived: false })).data.archivedAt, null);
    const first = (await req(path + '?limit=1')).data,
      last = (await req(path + '?limit=1&offset=1')).data;
    assert.equal(first.hasMore, true);
    assert.equal(last.hasMore, false);
    assert.notEqual(first.items[0].id, last.items[0].id);
  }
);
