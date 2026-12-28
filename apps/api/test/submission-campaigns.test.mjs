import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { dueStep } from '../dist/submission-campaigns.service.js';
import { projects, runs, submissionEvents, submissions } from '../dist/schema.js';

// No shipped playbook accepts the kind 'other', so the ranking holds only these directories.
function directory(name) {
  const url = 'https://' + name + '.example.com';
  return { schemaVersion: 1, revision: 1, id: 'directory:' + name, kind: 'directory', name, url,
    description: 'A directory of research tools.', topics: ['research'], accepts: ['other'], method: 'web-form',
    automation: 'prepared', form: { url: url + '/submit' }, eligibility: [], requires: [], policy: { generatedText: 'allowed' },
    cost: 'free', verifiedAt: '2026-12-07', staleAfterDays: 60 };
}

test('an approved target is due until its entry goes out', () => {
  assert.equal(dueStep(null), 'prepare');
  assert.equal(dueStep({ id: randomUUID(), state: 'draft' }), 'approve');
  assert.equal(dueStep({ id: randomUUID(), state: 'approved' }), 'send');
  for (const state of ['sending', 'sent', 'listed', 'withdrawn', 'declined']) assert.equal(dueStep({ id: randomUUID(), state }), null);
});

test('a campaign proposes targets from its goal, keeps the person\'s decisions and paces what comes due', { timeout: 120000 }, async t => {
  const token = randomBytes(32).toString('hex');
  const folder = mkdtempSync(join(tmpdir(), 'pinler-campaign-'));
  const names = ['alpha', 'bravo', 'charlie', 'delta', 'echo', 'foxtrot'];
  const files = names.map(name => {
    const file = join(folder, name + '.json');
    writeFileSync(file, JSON.stringify(directory(name)));
    return file;
  });
  process.env.PINLER_DESTINATION_FILES = files.join(',');
  process.env.PINLER_API_KEYS = JSON.stringify({ research: token });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.PINLER_DB_DRIVER;
  delete process.env.DATABASE_URL;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    rmSync(folder, { recursive: true, force: true });
    delete process.env.PINLER_DESTINATION_FILES;
  });
  await app.listen(0, '127.0.0.1');
  const db = app.get(ResearchDatabase).db;
  const [project] = await db.insert(projects).values({ tenant: 'research', name: 'Campaign', market: 'US', language: 'en',
    domain: 'example.org' }).returning();
  const root = (await app.getUrl()) + '/v1/projects/';
  async function call(method, path, body, projectId = project.id) {
    const response = await fetch(root + projectId + path, { method, body: body === undefined ? undefined : JSON.stringify(body),
      headers: { Authorization: 'Bearer ' + token, 'content-type': 'application/json' } });
    return { status: response.status, body: await response.json() };
  }
  const ids = view => view.targets.map(target => target.destinationId + ':' + target.state);

  const empty = await call('GET', '/submission-campaign');
  assert.equal(empty.status, 200);
  assert.deepEqual(empty.body, { campaign: null, targets: [], pace: null, due: [] });
  assert.equal((await call('POST', '/submission-campaign/approve-all', {})).status, 404, 'nothing to approve before a campaign exists');
  assert.equal((await call('GET', '/submission-campaign', undefined, randomUUID())).status, 404);
  assert.equal((await call('PUT', '/submission-campaign', { paceCount: 2, pacePer: 'day' })).status, 404,
    'a campaign needs the product profile to rank destinations');

  const profile = await call('PUT', '/profile', { name: 'Research desk', kind: 'other', summary: 'Tracks research evidence for a team.',
    description: 'A hosted research tracker.', websiteUrl: 'https://example.org', pricing: 'freemium', openSource: false,
    categories: ['research'] });
  assert.equal(profile.status, 200);
  const open = await call('POST', '/submissions', { destinationId: 'directory:alpha' });
  assert.equal(open.status, 201);

  for (const invalid of [{ paceCount: 0, pacePer: 'day' }, { paceCount: 2, pacePer: 'month' },
    { paceCount: 2, pacePer: 'day', goal: 'popularity' }, { paceCount: 2, pacePer: 'day', size: 0 }]) {
    assert.equal((await call('PUT', '/submission-campaign', invalid)).status, 400, JSON.stringify(invalid));
  }
  const saved = await call('PUT', '/submission-campaign', { size: 3, paceCount: 2, pacePer: 'day' });
  assert.equal(saved.status, 200);
  assert.equal(saved.body.campaign.goal, 'fit');
  assert.equal(saved.body.campaign.paused, false);
  assert.deepEqual(ids(saved.body), ['directory:bravo:proposed', 'directory:charlie:proposed', 'directory:delta:proposed'],
    'a destination with an open entry is not proposed again');
  assert.deepEqual(saved.body.pace, { count: 2, per: 'day', sent: 0, remaining: 2 });
  assert.deepEqual(saved.body.due, [], 'proposed targets wait for the person');

  const approved = await call('POST', '/submission-campaign/targets', { destinationId: 'directory:charlie', decision: 'approve' });
  assert.equal(approved.status, 200);
  assert.equal(approved.body.due.length, 1);
  assert.equal(approved.body.due[0].destinationId, 'directory:charlie');
  assert.equal(approved.body.due[0].next, 'prepare');
  assert.equal(approved.body.due[0].destination.name, 'charlie');
  const dropped = await call('POST', '/submission-campaign/targets', { destinationId: 'directory:bravo', decision: 'drop' });
  assert.equal(dropped.body.targets.find(target => target.destinationId === 'directory:bravo').state, 'dropped');
  for (const invalid of [{ destinationId: 'directory:bravo', decision: 'keep' }, { destinationId: 'not a destination', decision: 'drop' }]) {
    assert.equal((await call('POST', '/submission-campaign/targets', invalid)).status, 400);
  }
  assert.equal((await call('POST', '/submission-campaign/targets', { destinationId: 'directory:unknown', decision: 'approve' })).status, 404);

  const refreshed = await call('PUT', '/submission-campaign', { size: 3, paceCount: 2, pacePer: 'day' });
  assert.deepEqual(ids(refreshed.body), ['directory:bravo:dropped', 'directory:charlie:approved', 'directory:delta:proposed',
    'directory:echo:proposed'], 'saving keeps decisions and fills the rest up to the size');

  const prepared = await call('POST', '/submissions', { destinationId: 'directory:charlie' });
  assert.equal(prepared.status, 201);
  const preparedView = await call('GET', '/submission-campaign');
  assert.equal(preparedView.body.due[0].next, 'approve');
  assert.deepEqual(preparedView.body.due[0].submission, { id: prepared.body.id, state: 'draft' });

  const all = await call('POST', '/submission-campaign/approve-all', {});
  assert.equal(all.status, 200);
  assert.deepEqual(ids(all.body), ['directory:bravo:dropped', 'directory:charlie:approved', 'directory:delta:approved',
    'directory:echo:approved']);
  assert.deepEqual(all.body.due.map(target => target.destinationId), ['directory:charlie', 'directory:delta'],
    'the pace caps what comes due, in ranking order');

  // An entry sent for the product, through the campaign or not, uses up the pace for its window.
  const sentAt = offset => new Date(Date.now() - offset * 86400000);
  await db.update(submissions).set({ state: 'sent' }).where(eq(submissions.id, prepared.body.id));
  await db.insert(submissionEvents).values({ submissionId: prepared.body.id, kind: 'sent', state: 'sent', createdAt: sentAt(0) });
  await db.insert(submissionEvents).values({ submissionId: open.body.id, kind: 'sent', state: 'sent', createdAt: sentAt(3) });
  const paced = await call('GET', '/submission-campaign');
  assert.deepEqual(paced.body.pace, { count: 2, per: 'day', sent: 1, remaining: 1 });
  assert.deepEqual(paced.body.due.map(target => target.destinationId), ['directory:delta']);
  assert.equal(paced.body.targets.find(target => target.destinationId === 'directory:charlie').next, null);
  const weekly = await call('PUT', '/submission-campaign', { size: 3, paceCount: 2, pacePer: 'week' });
  assert.deepEqual(weekly.body.pace, { count: 2, per: 'week', sent: 2, remaining: 0 });
  assert.deepEqual(weekly.body.due, []);

  const added = await call('POST', '/submission-campaign/targets', { destinationId: 'directory:foxtrot', decision: 'approve' });
  assert.equal(added.body.targets.at(-1).destinationId, 'directory:foxtrot', 'a destination outside the list joins it at the end');
  const paused = await call('PUT', '/submission-campaign', { size: 3, paceCount: 5, pacePer: 'day', paused: true });
  assert.equal(paused.body.campaign.paused, true);
  assert.equal(paused.body.pace.remaining, 4);
  assert.deepEqual(paused.body.due, [], 'a paused campaign has nothing due');

  // The goal orders the targets: a measured site leads when the campaign aims at authority.
  await db.insert(runs).values({ id: randomUUID(), projectId: project.id, series: '4'.repeat(64), providerId: 'dataforseo',
    capability: 'backlinks', input: { target: 'echo.example.com' }, status: 'completed',
    observations: [{ kind: 'link-metric', label: 'referring domains', value: 300, details: { metric: 'referring_domains' } }] });
  const authority = await call('PUT', '/submission-campaign', { goal: 'authority', size: 3, paceCount: 5, pacePer: 'day' });
  assert.equal(authority.body.campaign.goal, 'authority');
  assert.equal(authority.body.targets[0].destinationId, 'directory:echo');
  assert.equal(authority.body.due[0].destinationId, 'directory:echo');
});
