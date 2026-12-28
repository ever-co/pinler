import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';
import { getTableConfig } from 'drizzle-orm/pg-core';
import { projectDataTables } from '../dist/anonymous-workspaces.js';
import { createApp } from '../dist/app.js';
import { demoAccessKey } from '../dist/demo.js';
import { DemoWorkspaces } from '../dist/demo-workspaces.service.js';
import { QueueWorker } from '../dist/queue-worker.js';
import * as schema from '../dist/schema.js';
import { SubmissionTracker } from '../dist/submission-tracker.js';

const secret = randomBytes(32).toString('base64url');
const hour = 60 * 60 * 1000;
const key = role => demoAccessKey(secret, role);

async function start(env) {
  for (const name of ['PINLER_DEMO', 'PINLER_DEMO_SECRET', 'PINLER_DEMO_RESET_HOURS', 'PINLER_API_KEYS', 'DATABASE_URL', 'PINLER_DB_DRIVER'])
    delete process.env[name];
  Object.assign(process.env, { PINLER_DATA_DIR: 'memory://' }, env);
  const app = await createApp();
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function call(method, path, token, body) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { ...(token && { authorization: 'Bearer ' + token }), ...(body && { 'content-type': 'application/json' }) },
      body: body && JSON.stringify(body) });
    return { status: response.status, body: await response.json().catch(() => null) };
  }
  return { app, call };
}

test('the role keys derive from the shared secret the web server also holds', () => {
  assert.equal(demoAccessKey('x'.repeat(32), 'founder'), '2-PqOaudZh85rIeOYqTlNaOZWToO-ZgvWYkOLThsl7Q');
});

test('an installation without demo mode has no demo roles and no role keys', async t => {
  const operator = randomBytes(32).toString('base64url');
  const { app, call } = await start({ PINLER_API_KEYS: JSON.stringify({ alpha: operator }), PINLER_DEMO_SECRET: secret });
  t.after(() => app.close());
  assert.equal((await call('GET', '/demo')).status, 404);
  assert.equal((await call('GET', '/projects', key('founder'))).status, 401);
  assert.deepEqual((await call('GET', '/projects', operator)).body, []);
  const live = await call('POST', '/projects', operator, { name: 'Live', domain: 'live.example' });
  assert.notEqual((await call('PATCH', '/providers/serpapi/settings', operator, { enabled: false })).body?.code, 'DEMO_UNAVAILABLE');
  assert.notEqual((await call('POST', '/projects/' + live.body.id + '/runs', operator,
    { providerId: 'serpapi', capability: 'rank', input: { query: 'tents' } })).body?.code, 'DEMO_UNAVAILABLE');
});

test('demo mode lists its roles and each role key opens a workspace of its own', async t => {
  const { app, call } = await start({ PINLER_DEMO: 'true', PINLER_DEMO_SECRET: secret });
  t.after(() => app.close());
  const described = await call('GET', '/demo');
  assert.equal(described.status, 200);
  assert.equal(described.body.resetHours, 24);
  assert.deepEqual(described.body.roles.map(role => role.id), ['marketing-lead', 'agency-strategist', 'founder']);
  const added = await call('POST', '/projects', key('marketing-lead'), { name: 'Visitor project', domain: 'visitor.example' });
  assert.equal(added.status, 201);
  assert.equal((await call('GET', '/projects/' + added.body.id, key('marketing-lead'))).status, 200);
  assert.equal((await call('GET', '/projects/' + added.body.id, key('founder'))).status, 404);
  assert.equal((await call('GET', '/projects', 'another-key-that-is-long-enough-to-check-0001')).status, 401);
});

test('demo mode runs no live research and stores no provider keys', async t => {
  const { app, call } = await start({ PINLER_DEMO: 'true', PINLER_DEMO_SECRET: secret });
  t.after(() => app.close());
  const project = (await call('POST', '/projects', key('founder'), { name: 'Visitor project', domain: 'visitor.example' })).body;
  const runs = '/projects/' + project.id + '/runs';
  const live = await call('POST', runs, key('founder'),
    { providerId: 'searchapi', capability: 'answers', input: { prompt: 'Which tent is best?' } });
  assert.equal(live.status, 403);
  assert.equal(live.body.code, 'DEMO_UNAVAILABLE');
  const crawl = await call('POST', runs, key('founder'),
    { providerId: 'page-audit', capability: 'audit', input: { url: 'https://visitor.example/' } });
  assert.equal(crawl.body.code, 'DEMO_UNAVAILABLE');
  for (const [method, path, body] of [
    ['PATCH', '/providers/serpapi/settings', { credentials: { SERPAPI_KEY: 'visitor-key' } }],
    ['POST', '/providers/google-search-console/oauth/start'],
    ['POST', '/projects/' + project.id + '/profile/facts'],
    ['POST', '/projects/' + project.id + '/submissions', { destinationId: 'any-destination' }],
  ]) {
    const refused = await call(method, path, key('founder'), body);
    assert.equal(refused.status, 403, method + ' ' + path);
    assert.equal(refused.body.code, 'DEMO_UNAVAILABLE');
  }

  const imported = await call('POST', runs, key('founder'),
    { providerId: 'answer-evidence', capability: 'answers',
      input: { prompt: 'Which tent is best?', engine: 'Chat assistant', answer: 'Visitor makes one.', brand: 'Visitor' } });
  assert.equal(imported.status, 202);
  let status;
  for (let attempt = 0; attempt < 50 && status !== 'completed'; attempt++) {
    await sleep(100);
    status = (await call('GET', runs + '/' + imported.body.id, key('founder'))).body.status;
  }
  assert.equal(status, 'completed');
});

test('demo mode reads no outside site, calls no writer and publishes nowhere', async t => {
  const { app, call } = await start({ PINLER_DEMO: 'true', PINLER_DEMO_SECRET: secret });
  t.after(() => app.close());
  const id = randomUUID();
  const project = '/projects/' + id;
  const content = project + '/content';
  const refusals = {
    'cannot store provider keys': [['PUT', '/github-connection'], ['DELETE', '/github-connection']],
    'does not use GitHub': [['POST', project + '/submissions/' + id + '/send'], ['POST', project + '/submissions/' + id + '/check']],
    'does not read outside sites': [
      ['POST', project + '/ownership/check'], ['POST', project + '/cited-pages/' + id + '/check'],
      ['POST', project + '/prospects/' + id + '/check'], ['POST', project + '/prospects/' + id + '/contacts/refresh'],
      ['POST', project + '/pitches'], ['POST', project + '/outreach/' + id + '/check'],
      ['POST', content + '/link-pages/refresh'], ['POST', content + '/site/key-check'],
      ['POST', content + '/articles/' + id + '/index-check'], ['GET', content + '/articles/' + id + '/cover-options'],
      ['PUT', content + '/articles/' + id + '/cover'], ['GET', content + '/video-lookup'],
    ],
    'does not write with AI': [
      ['POST', project + '/submissions/' + id + '/summary-suggestion'], ['POST', project + '/pitches/' + id + '/write'],
      ['POST', content + '/headlines/' + id + '/write'], ['POST', content + '/articles/' + id + '/tool/write'],
    ],
    'does not publish anywhere': [
      ['PATCH', content + '/site'], ['POST', content + '/index-pings/' + id + '/retry'], ['POST', content + '/webhooks'],
      ['PATCH', content + '/webhooks/' + id], ['POST', content + '/deliveries/' + id + '/retry'],
      ['POST', content + '/cms-connections'], ['PATCH', content + '/cms-connections/' + id],
      ['POST', content + '/cms-connections/' + id + '/check'], ['POST', content + '/cms-syncs/' + id + '/retry'],
      ['PATCH', content + '/repository'], ['POST', content + '/repository/check'],
      ['POST', content + '/repository-syncs/' + id + '/retry'],
    ],
    'does not run the free tools': [['GET', '/public-tools/outline?url=https://visitor.example/'], ['POST', '/public-tools/title-ideas']],
  };
  for (const [reason, routes] of Object.entries(refusals)) {
    for (const [method, path] of routes) {
      const refused = await call(method, path, key('founder'));
      assert.equal(refused.status, 403, method + ' ' + path);
      assert.equal(refused.body.code, 'DEMO_UNAVAILABLE', method + ' ' + path);
      assert.match(refused.body.message, new RegExp(reason), method + ' ' + path);
    }
  }
});

test('the queued jobs and the submission checks stay off in demo mode', async t => {
  t.after(() => { delete process.env.PINLER_DEMO; });
  Object.assign(process.env, { PINLER_DEMO_SECRET: secret });
  delete process.env.PINLER_DEMO_RESET_HOURS;
  async function claims(demo) {
    process.env.PINLER_DEMO = String(demo);
    let claimed = 0;
    const worker = new QueueWorker({ name: 'Demo test', parallel: 1, lost: 'lost', unavailable: 'unavailable',
      claim: async () => { claimed += 1; return undefined; }, run: async () => {} });
    worker.start(60_000);
    await worker.wake();
    await worker.shutdown();
    return claimed > 0;
  }
  assert.equal(await claims(true), false);
  assert.equal(await claims(false), true);

  t.mock.timers.enable({ apis: ['setInterval'] });
  async function checks(enabled) {
    let checked = 0;
    const submissions = { claimSending: async () => [], claimDue: async () => { checked += 1; return []; } };
    const tracker = new SubmissionTracker(submissions, { sendDue: async () => {} }, { enabled });
    tracker.onApplicationBootstrap();
    t.mock.timers.tick(60_000);
    await tracker.beforeApplicationShutdown();
    return checked;
  }
  assert.equal(await checks(true), 0);
  assert.equal(await checks(false), 1);
});

test('each role opens a workspace seeded with invented research', { timeout: 120000 }, async t => {
  const { app, call } = await start({ PINLER_DEMO: 'true', PINLER_DEMO_SECRET: secret });
  t.after(() => app.close());

  const [trailhead] = (await call('GET', '/projects', key('marketing-lead'))).body;
  assert.equal(trailhead.domain, 'trailhead-gear.example');
  const project = '/projects/' + trailhead.id;
  const runs = (await call('GET', project + '/runs?limit=200', key('marketing-lead'))).body;
  assert.ok(runs.length >= 90);
  assert.ok(runs.every(run => run.status === 'completed' && run.observations.length > 0));
  assert.deepEqual([...new Set(runs.map(run => run.providerId))].sort(), ['answer-evidence', 'page-audit']);
  const dashboard = (await call('GET', project + '/dashboard', key('marketing-lead'))).body;
  assert.ok(dashboard.answerCoverage.some(row => row.mentioned > 0));
  assert.equal((await call('GET', project + '/audit-history', key('marketing-lead'))).body.items.length, 3);
  const actions = (await call('GET', project + '/actions', key('marketing-lead'))).body;
  assert.ok(actions.some(action => action.status === 'verified'));
  assert.equal((await call('GET', project + '/saved-views', key('marketing-lead'))).body.items.length, 2);

  const agency = (await call('GET', '/projects', key('agency-strategist'))).body;
  assert.equal(agency.length, 4);
  const owner = agency.find(item => item.domain === 'northbeam-digital.example');
  const reports = '/projects/' + owner.id + '/agency-reports';
  const [report] = (await call('GET', reports, key('agency-strategist'))).body;
  const sources = (await call('GET', reports + '/' + report.id + '/sources', key('agency-strategist'))).body;
  assert.ok(JSON.stringify(sources).includes('Trailhead Gear'));

  const [tidepool] = (await call('GET', '/projects', key('founder'))).body;
  const submissions = (await call('GET', '/projects/' + tidepool.id + '/submissions', key('founder'))).body;
  assert.ok(submissions.length >= 5);
  assert.ok(submissions.some(item => item.state === 'draft'));
  assert.ok(submissions.some(item => item.state === 'sent' || item.state === 'listed'));
});

test('the reset replaces what visitors changed once the interval has passed, and only demo data', { timeout: 120000 }, async t => {
  const operator = randomBytes(32).toString('base64url');
  const { app, call } = await start({ PINLER_DEMO: 'true', PINLER_DEMO_SECRET: secret, PINLER_DEMO_RESET_HOURS: '6',
    PINLER_API_KEYS: JSON.stringify({ operator }) });
  t.after(() => app.close());
  const visitor = key('marketing-lead');
  const added = await call('POST', '/projects', visitor, { name: 'Visitor project', domain: 'visitor.example' });
  assert.equal(added.status, 201);
  const kept = await call('POST', '/projects', operator, { name: 'Operator project', domain: 'operator.example' });
  const before = (await call('GET', '/projects', visitor)).body;
  const workspaces = app.get(DemoWorkspaces);

  assert.equal(await workspaces.resetIfDue(new Date(Date.now() + 5 * hour)), false);
  assert.equal((await call('GET', '/projects', visitor)).body.length, before.length);

  assert.equal(await workspaces.resetIfDue(new Date(Date.now() + 7 * hour)), true);
  const after = (await call('GET', '/projects', visitor)).body;
  assert.deepEqual(after.map(project => project.name), ['Trailhead Gear']);
  assert.notEqual(after[0].id, before.find(project => project.name === 'Trailhead Gear').id);
  assert.deepEqual((await call('GET', '/projects', operator)).body.map(project => project.id), [kept.body.id]);
});

test('every table holding project data is removed with a tenant', () => {
  const tables = Object.values(schema).filter(value => {
    try { return Boolean(getTableConfig(value).name); } catch { return false; }
  });
  const removed = new Set(projectDataTables.map(table => getTableConfig(table).name));
  const dependents = new Set(['projects']);
  for (let grew = true; grew;) {
    grew = false;
    for (const table of tables) {
      const config = getTableConfig(table);
      const parents = config.foreignKeys.map(item => getTableConfig(item.reference().foreignTable).name);
      if (!dependents.has(config.name) && parents.some(parent => dependents.has(parent))) {
        dependents.add(config.name);
        grew = true;
      }
    }
  }
  assert.deepEqual([...dependents].filter(name => !removed.has(name)), []);
});
