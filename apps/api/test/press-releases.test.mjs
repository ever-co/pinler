import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import test from 'node:test';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { outreachSettings, productProfiles, projects } from '../dist/schema.js';

const complete = { headline: 'Pg Bridge 2.0 reads replicas', city: 'Lyon', releaseDate: '2026-12-15',
  body: 'Pg Bridge 2.0 is out today.', contactEmail: 'press@pg-bridge.example.com',
  quotes: [{ text: 'We moved every report to a replica in a day.', speaker: 'Dana Ortiz', role: 'CTO, Example Salons', confirmed: true }] };

test('a press release is drafted, approved as read and exported', { timeout: 120000 }, async t => {
  const tokens = { research: randomBytes(32).toString('hex'), other: randomBytes(32).toString('hex') };
  process.env.PINLER_API_KEYS = JSON.stringify(tokens);
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.PINLER_DB_DRIVER;
  delete process.env.DATABASE_URL;
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const db = app.get(ResearchDatabase).db;
  const [project] = await db.insert(projects).values({ tenant: 'research', name: 'Pg Bridge', market: 'US', language: 'en',
    domain: 'pg-bridge.example.com' }).returning();
  const root = (await app.getUrl()) + '/v1/projects/' + project.id + '/press-releases';
  async function call(method, path, body, token = tokens.research) {
    const response = await fetch(root + path, { method, body: body === undefined ? undefined : JSON.stringify(body),
      headers: { Authorization: 'Bearer ' + token, 'content-type': 'application/json' } });
    return { status: response.status, body: await response.json() };
  }

  const bare = await call('POST', '', { kind: 'launch' });
  assert.equal(bare.status, 201);
  assert.deepEqual([bare.body.about, bare.body.contactName, bare.body.state, bare.body.revision], ['', '', 'draft', 1]);

  await db.insert(productProfiles).values({ projectId: project.id, name: 'Pg Bridge', kind: 'mcp-server',
    summary: 'PostgreSQL for any client.', description: 'Pg Bridge is an open-source server for PostgreSQL.', pricing: 'free',
    openSource: true });
  await db.insert(outreachSettings).values({ projectId: project.id,
    sender: { name: 'Marie Laurent', company: null, postalAddress: null, optOut: null } });
  const created = await call('POST', '', { kind: 'version', headline: '  Pg Bridge 2.0 reads replicas ' });
  assert.equal(created.body.headline, complete.headline);
  assert.equal(created.body.about, 'Pg Bridge is an open-source server for PostgreSQL.');
  assert.equal(created.body.contactName, 'Marie Laurent');
  const path = '/' + created.body.id;

  const early = await call('POST', path + '/approve', { contentHash: created.body.contentHash });
  assert.equal(early.status, 400);
  assert.equal(early.body.message, 'Add the city and the release date. A release opens with both.');

  const unconfirmed = [{ ...complete.quotes[0], confirmed: 'yes' }];
  const draft = await call('PATCH', path, { ...complete, revision: 1, quotes: unconfirmed });
  assert.equal(draft.status, 200);
  assert.deepEqual([draft.body.revision, draft.body.releaseDate, draft.body.quotes[0].confirmed], [2, '2026-12-15', false]);
  assert.deepEqual(draft.body.checks.map(check => check.code), ['quote-not-confirmed', 'body-length']);
  const blocked = await call('POST', path + '/approve', { contentHash: draft.body.contentHash });
  assert.equal(blocked.status, 400);

  assert.equal((await call('PATCH', path, { revision: 1, city: 'Paris' })).status, 409);
  const ready = await call('PATCH', path, { revision: 2, quotes: complete.quotes });
  const outdated = await call('POST', path + '/approve', { contentHash: draft.body.contentHash });
  assert.equal(outdated.status, 409);
  const approved = await call('POST', path + '/approve', { contentHash: ready.body.contentHash });
  assert.deepEqual([approved.status, approved.body.state, approved.body.approved, approved.body.revision], [200, 'approved', true, 4]);

  const unchanged = await call('PATCH', path, { revision: 4, city: 'Lyon' });
  assert.deepEqual([unchanged.body.state, unchanged.body.revision], ['approved', 4]);
  const text = await call('GET', path + '/export?format=text');
  assert.equal(text.body.approved, true);
  assert.ok(text.body.content.startsWith('Pg Bridge 2.0 reads replicas\n\nLYON, December 15, 2026: Pg Bridge 2.0 is out today.\n'));
  assert.ok((await call('GET', path + '/export')).body.content.startsWith('# Pg Bridge'));
  assert.equal((await call('GET', path + '/export?format=pdf')).status, 400);

  const archived = await call('POST', path + '/archive', {});
  assert.equal(archived.body.state, 'archived');
  assert.equal((await call('PATCH', path, { revision: archived.body.revision, city: 'Paris' })).status, 409);
  const restored = await call('POST', path + '/restore', {});
  assert.deepEqual([restored.body.state, restored.body.approved], ['approved', true]);
  const changed = await call('PATCH', path, { revision: restored.body.revision, city: 'Paris', subheading: 'Reports no longer slow the app' });
  assert.deepEqual([changed.body.state, changed.body.approved, changed.body.approvedAt], ['draft', false, null]);
  const cleared = await call('PATCH', path, { revision: changed.body.revision, subheading: null, releaseDate: null });
  assert.deepEqual([cleared.body.subheading, cleared.body.releaseDate], [null, null]);

  const list = await call('GET', '');
  assert.deepEqual(list.body.releases.map(release => release.id), [created.body.id, bare.body.id]);
  assert.deepEqual(list.body.counts, { draft: 2, approved: 0, archived: 0 });
  const filtered = await call('GET', '?state=approved');
  assert.deepEqual([filtered.body.releases.length, filtered.body.total], [0, 0]);
  assert.equal((await call('GET', '?state=sent')).status, 400);

  const revision = cleared.body.revision;
  const refused = { headline: null, city: null, body: null, quotes: null, evidence: null, about: null, contactName: null };
  for (const [field, value] of Object.entries(refused)) {
    assert.equal((await call('PATCH', path, { revision, [field]: value })).status, 400, field + ' is required');
  }
  const wrong = [{ releaseDate: '2026-02-31' }, { releaseDate: '2026-12-15T10:00:00Z' }, { contactEmail: 'press' },
    { evidence: ['javascript:alert(1)'] }, { quotes: [{ speaker: 'Dana Ortiz' }] }, { quotes: Array(6).fill(complete.quotes[0]) },
    { quotes: [{ ...complete.quotes[0], speaker: 'D'.repeat(121) }] }, { state: 'approved' }];
  for (const change of wrong) {
    assert.equal((await call('PATCH', path, { revision, ...change })).status, 400, JSON.stringify(change).slice(0, 80));
  }

  assert.equal((await call('GET', '/' + randomUUID())).status, 404);
  const foreign = [['GET', ''], ['GET', path], ['GET', path + '/export'], ['POST', path + '/archive', {}]];
  for (const [method, route, body] of foreign) {
    assert.equal((await call(method, route, body, tokens.other)).status, 404, method + ' ' + route + ' from another workspace');
  }
});
