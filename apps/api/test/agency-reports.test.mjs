import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { setTimeout as sleep } from 'node:timers/promises';
import { test } from 'node:test';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { agencyReports, projects } from '../dist/schema.js';

test(
  'independent project consent, frozen share scopes, aggregate-only pagination and immediate revocation',
  { timeout: 90000 },
  async (t) => {
    const keys = Object.fromEntries(
      ['agency', 'north', 'south', 'other'].map((name) => [name, randomBytes(32).toString('hex')]),
    );
    Object.assign(process.env, {
      PINLER_API_KEYS: JSON.stringify(keys),
      PINLER_DATA_DIR: 'memory://',
      PINLER_REPORT_DEFINITIONS: '',
      PINLER_METERED_RUN_LIMITS: '{"*":0}',
    });
    delete process.env.DATABASE_URL;
    delete process.env.PINLER_DB_DRIVER;
    // Only an explicitly designated acceptance database may replace the in-memory test database.
    if (process.env.PINLER_TEST_DATABASE_URL) process.env.DATABASE_URL = process.env.PINLER_TEST_DATABASE_URL;
    const app = await createApp();
    t.after(() => app.close());
    await app.listen(0, '127.0.0.1');
    const url = (await app.getUrl()) + '/v1';
    const db = app.get(ResearchDatabase).db;
    async function req(method, path, token, body) {
      const res = await fetch(url + path, {
        method,
        headers: { 'content-type': 'application/json', ...(token ? { authorization: 'Bearer ' + token } : {}) },
        body: body === undefined ? undefined : JSON.stringify(body),
      });
      return { status: res.status, data: await res.json(), cache: res.headers.get('cache-control') };
    }
    const ids = {};
    for (const name of ['agency', 'north', 'south'])
      ids[name] = (
        await req('POST', '/projects', keys[name], { name: 'Private ' + name, domain: 'site.example' })
      ).data.id;
    const reports = '/projects/' + ids.agency + '/agency-reports';
    const report = (await req('POST', reports, keys.agency, { title: 'Client visibility' })).data;
    const path = reports + '/' + report.id,
      shared = '/shared/agency-reports/' + report.id;
    const read = (token, query = '') => req('GET', shared + query, token);
    const source = (name) => '/projects/' + ids[name] + '/agency-approvals';
    const preview = (name) => '/projects/' + ids[name] + '/agency-invitations/preview';
    const payload = {
      providerId: 'answer-evidence',
      capability: 'answers',
      input: {
        prompt: 'Private buying question',
        answer: 'Private answer wording.',
        engine: 'Private engine',
        comparisonDomains: 'rival.example',
        citations: ['https://rival.example/private-guide'],
      },
    };
    async function seed(name) {
      const runPath = '/projects/' + ids[name] + '/runs',
        run = (await req('POST', runPath, keys[name], payload)).data;
      for (let i = 0; i < 150; i++) {
        const runState = (await req('GET', runPath + '/' + run.id, keys[name])).data.status;
        if (runState === 'completed') return run.id;
        assert.notEqual(runState, 'failed');
        await sleep(100);
      }
      assert.fail('Fixture collection did not complete.');
    }
    const runIds = await Promise.all([seed('north'), seed('south')]);
    await seed('north');
    assert.equal((await req('GET', path + '/summary', keys.north)).status, 404);
    assert.equal((await req('GET', path + '/summary', keys.agency)).data.totalSources, 0);
    assert.equal((await read(keys.agency)).status, 404);
    assert.equal((await read()).status, 404);
    const { token: invite } = (await req('POST', path + '/invitation', keys.agency)).data;
    const northPreview = await req('POST', preview('north'), keys.north, { token: invite });
    assert.deepEqual(
      [northPreview.status, northPreview.data.title, northPreview.data.dataset],
      [200, 'Client visibility', 'answer-citation-evidence'],
    );
    assert.equal((await req('POST', preview('north'), keys.other, { token: invite })).status, 404);
    const grant = (name, overrides = {}) =>
      req('POST', source(name), keys[name], {
        reportId: report.id,
        token: invite,
        label: name.toUpperCase(),
        dataset: 'answer-citation-evidence',
        ...overrides,
      });
    assert.equal((await grant('north', { dataset: 'raw-runs' })).status, 400);
    assert.equal((await grant('north', { reportId: randomUUID() })).status, 404);
    const [initial, replay] = await Promise.all([grant('north'), grant('north')]);
    const n = initial.data;
    assert.ok(n.approvalId);
    assert.equal(replay.data.approvalId, n.approvalId);
    const issue = (approvals, hours = 24) =>
      req('POST', path + '/share', keys.agency, { approvalIds: approvals, hours });
    for (const ids of [[], [randomUUID()], [n.approvalId, n.approvalId]])
      assert.equal((await issue(ids)).status, 400);
    assert.equal((await issue([n.approvalId], 721)).status, 400);
    const first = (await issue([n.approvalId])).data.token;
    const [active] = await db.select().from(agencyReports).where(eq(agencyReports.id, report.id));
    assert.equal(active.inviteHash.length, 64);
    assert.notEqual(active.inviteHash, invite);
    assert.equal(active.shareHash.length, 64);
    assert.notEqual(active.shareHash, first);
    const s = (await grant('south')).data;
    assert.equal((await read(first)).data.totalSources, 1);
    const next = (await issue([n.approvalId, s.approvalId])).data.token;
    assert.equal((await read(first)).status, 404);
    assert.equal((await read(next, '?limit=0')).status, 400);
    const sharedFirst = await read(next, '?limit=1'),
      sharedSecond = await read(next, '?limit=1&offset=1');
    assert.equal(sharedFirst.cache, 'private, no-store');
    assert.equal(sharedFirst.status, 200);
    assert.deepEqual(Object.keys(sharedFirst.data).sort(), [
      'coverage',
      'dataset',
      'limit',
      'offset',
      'sources',
      'title',
      'totalSources',
      'version',
    ]);
    assert.deepEqual(Object.keys(sharedFirst.data.sources[0]).sort(), ['coverage', 'label']);
    assert.deepEqual(
      [sharedFirst.data.totalSources, sharedFirst.data.sources[0].label, sharedSecond.data.sources[0].label],
      [2, 'NORTH', 'SOUTH'],
    );
    assert.equal(sharedFirst.data.coverage['competing-no-owned'], 2);
    assert.equal(sharedFirst.data.sources[0].coverage['competing-no-owned'], 1);
    const serialized = JSON.stringify(sharedFirst.data);
    for (const secret of [
      'Private',
      'rival.example',
      'site.example',
      ...Object.values(ids),
      ...runIds,
      invite,
      next,
      ...Object.values(keys),
    ])
      assert.ok(
        !serialized.includes(secret),
        'The public report must only contain the approved aggregate fields.',
      );
    assert.equal((await req('DELETE', source('north') + '/' + n.approvalId, keys.south)).status, 404);
    assert.equal((await req('DELETE', source('north') + '/' + n.approvalId, keys.north)).status, 200);
    assert.equal((await read(next)).data.totalSources, 1);
    const newNorth = (await grant('north')).data;
    assert.notEqual(newNorth.approvalId, n.approvalId);
    assert.equal((await read(next)).data.totalSources, 1);
    assert.equal((await req('GET', path + '/summary', keys.agency)).data.totalSources, 2);
    await db.update(projects).set({ tenant: 'other' }).where(eq(projects.id, ids.south));
    assert.equal((await read(next)).data.totalSources, 0);
    await req('DELETE', path + '/share', keys.agency);
    assert.equal((await read(next)).status, 404);
    const expired = (await issue([newNorth.approvalId])).data.token;
    await db
      .update(agencyReports)
      .set({ shareExpiresAt: new Date(Date.now() - 5000) })
      .where(eq(agencyReports.id, report.id));
    assert.equal((await read(expired)).status, 404);
    const final = (await issue([newNorth.approvalId])).data.token;
    await req('DELETE', path + '/invitation', keys.agency);
    assert.equal((await req('POST', preview('north'), keys.north, { token: invite })).status, 404);
    assert.equal((await read(final)).data.totalSources, 1);
    await db.update(projects).set({ tenant: 'other' }).where(eq(projects.id, ids.agency));
    assert.equal((await read(final)).status, 404);
    assert.equal((await req('GET', path + '/summary', keys.agency)).status, 404);
    assert.equal((await req('GET', path + '/summary', keys.other)).status, 404);
  },
);
