import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { test } from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { urlInspectionEndpoint } from '@ever-pinler/providers';
import { sql } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ContentIndexInspector, nextCheckAt } from '../dist/content-index-checks.service.js';
import { ResearchDatabase } from '../dist/database.js';

const day = 86_400_000;
const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const body = 'Salon no-shows cost a chair a full slot.\n\n## Reminders\n\n' + filler(320);
const meta = 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.';
const address = 'https://slotwise.example.com/blog/how-to-cut-no-shows-at-a-salon';
const searchConsole = { domain: 'slotwise.example.com', siteUrl: 'sc-domain:slotwise.example.com', accessToken: 'access-1' };

// Answers every inspection the way the test says, and records which addresses were asked about.
function googleStandIn(t) {
  const native = globalThis.fetch;
  const google = { asked: [], answer: () => Response.json({}) };
  globalThis.fetch = async (url, init) => {
    if (String(url) !== urlInspectionEndpoint) return native(url, init);
    assert.equal(new Headers(init.headers).get('authorization'), 'Bearer access-1');
    const asked = JSON.parse(init.body);
    google.asked.push(asked.inspectionUrl);
    return google.answer(asked);
  };
  t.after(() => { globalThis.fetch = native; });
  return google;
}

const verdict = (value, coverage, extra = {}) => () => Response.json({ inspectionResult: {
  inspectionResultLink: 'https://search.google.com/search-console/inspect?id=1',
  indexStatusResult: { verdict: value, coverageState: coverage, ...extra },
} });

async function start(t, { connected = true } = {}) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  delete process.env.PINLER_GOOGLE_CONNECTIONS;
  const google = googleStandIn(t);
  const app = await createApp();
  t.after(async () => app.close());
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, payload, key = alpha) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json' },
      body: payload === undefined ? undefined : JSON.stringify(payload) });
    const text = await response.text();
    return { status: response.status, body: text ? JSON.parse(text) : undefined };
  }
  if (connected) {
    const saved = await request('PATCH', '/providers/search-console/settings', { credentials: searchConsole });
    assert.equal(saved.status, 200, JSON.stringify(saved.body));
  }
  const project = (await request('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com' })).body;
  const path = '/projects/' + project.id + '/content';
  await request('PATCH', path + '/site', { articleAddress: 'https://slotwise.example.com/blog/{slug}' });
  const added = await request('POST', path + '/headlines', { headlines: [
    { headline: 'How to cut no-shows at a salon', keyword: 'salon no-shows' },
  ] });
  const created = (await request('POST', path + '/headlines/' + added.body.inserted[0].id + '/article',
    { metaDescription: meta, markdown: body })).body;
  const article = path + '/articles/' + created.id;
  const inspector = app.get(ContentIndexInspector);
  const db = app.get(ResearchDatabase).db;
  async function publish(contentHash) {
    await request('POST', article + '/approve', { contentHash });
    return request('POST', article + '/publish', { contentHash });
  }
  async function checks() {
    return (await request('GET', path + '/index-checks')).body;
  }
  async function settled(done) {
    for (let attempt = 0; attempt < 200; attempt++) {
      await inspector.wake();
      const list = await checks();
      if (done(list)) return list;
      await delay(50);
    }
    throw new Error('The index checks did not settle.');
  }
  // Moves a check's schedule into the past, as if the article had gone live that many days ago.
  async function liveFor(days) {
    await db.execute(sql`update content_index_checks set started_at = now() - make_interval(days => ${days}),
      available_at = now() where state = 'waiting'`);
  }
  return { request, beta, path, article, created, google, publish, checks, settled, liveFor };
}

const answered = (count) => (list) => list[0]?.checks === count && list[0].state !== 'checking';

test('Search Console is asked one, three, seven and fourteen days after an address goes live', () => {
  const live = new Date('2026-12-01T10:00:00.000Z');
  const at = (days) => new Date(live.getTime() + days * day);
  assert.deepEqual(nextCheckAt(live, live), at(1));
  assert.deepEqual(nextCheckAt(live, at(1)), at(3));
  assert.deepEqual(nextCheckAt(live, at(5)), at(7));
  assert.deepEqual(nextCheckAt(live, at(7)), at(14));
  assert.equal(nextCheckAt(live, at(14)), null);
});

test('publishing waits a day, then each answer is kept until Google indexes the address', { timeout: 90000 }, async t => {
  const { request, article, created, google, publish, checks, settled, liveFor } = await start(t);
  await publish(created.contentHash);
  let [check] = await checks();
  assert.equal(check.url, address);
  assert.equal(check.state, 'waiting');
  assert.equal(check.articleTitle, 'How to cut no-shows at a salon');
  assert.equal(Date.parse(check.availableAt) - Date.parse(check.startedAt), day);
  assert.equal(google.asked.length, 0);

  google.answer = verdict('NEUTRAL', 'Discovered - currently not indexed');
  await liveFor(1);
  [check] = await settled(answered(1));
  assert.equal(check.state, 'waiting');
  assert.equal(check.coverage, 'Discovered - currently not indexed');
  assert.equal(Date.parse(check.availableAt) - Date.parse(check.startedAt), 3 * day);

  await liveFor(15);
  [check] = await settled(answered(2));
  assert.equal(check.state, 'not_indexed');

  google.answer = verdict('PASS', 'Submitted and indexed', { lastCrawlTime: '2026-12-07T08:15:00Z' });
  const asked = await request('POST', article + '/index-check');
  assert.equal(asked.status, 200);
  [check] = await settled(answered(3));
  assert.equal(check.state, 'indexed');
  assert.equal(check.verdict, 'PASS');
  assert.equal(check.lastCrawlAt, '2026-12-07T08:15:00.000Z');
  assert.equal(check.reportUrl, 'https://search.google.com/search-console/inspect?id=1');
  assert.deepEqual(google.asked, [address, address, address]);
});

test('a new slug stops the old address, and unpublishing stops the checks until it goes live again', { timeout: 90000 }, async t => {
  const { request, article, created, google, publish, checks, settled } = await start(t);
  await publish(created.contentHash);
  google.answer = verdict('PASS', 'Submitted and indexed');
  await request('POST', article + '/index-check');
  await settled(list => list[0]?.state === 'indexed');
  const renamed = (await request('PATCH', article, { revision: 1, slug: 'salon-no-shows' })).body;
  await publish(renamed.contentHash);
  let list = await checks();
  assert.deepEqual(list.map(check => [check.url, check.state]), [
    ['https://slotwise.example.com/blog/salon-no-shows', 'waiting'],
    [address, 'stopped'],
  ]);
  assert.equal(list[1].error, 'The article moved to another address.');

  await request('POST', article + '/unpublish');
  list = await checks();
  assert.deepEqual(list.map(check => check.state), ['stopped', 'stopped']);
  assert.equal(list[0].error, 'The article was taken down.');
  const refused = await request('POST', article + '/index-check');
  assert.equal(refused.status, 409);

  await publish(renamed.contentHash);
  list = await checks();
  assert.deepEqual(list.map(check => check.state), ['waiting', 'stopped']);
  assert.equal(list[0].error, null);
});

test('without Search Console nothing is queued, and checking is refused until it is connected', { timeout: 60000 }, async t => {
  const { request, article, created, publish, checks, settled, google } = await start(t, { connected: false });
  await publish(created.contentHash);
  assert.deepEqual(await checks(), []);
  const refused = await request('POST', article + '/index-check');
  assert.equal(refused.status, 409);
  assert.match(refused.body.message, /Connect Search Console/);

  await request('PATCH', '/providers/search-console/settings', { credentials: searchConsole });
  google.answer = verdict('NEUTRAL', 'URL is unknown to Google');
  const asked = await request('POST', article + '/index-check');
  assert.equal(asked.status, 200);
  const [check] = await settled(answered(1));
  assert.equal(check.state, 'waiting');
  assert.equal(check.coverage, 'URL is unknown to Google');

  await request('PATCH', '/providers/search-console/settings', { enabled: false });
  const off = await request('POST', article + '/index-check');
  assert.equal(off.status, 409);
});

test('a refused account stops the check, while an outage is tried again later', { timeout: 60000 }, async t => {
  const { request, article, created, publish, settled, google } = await start(t);
  await publish(created.contentHash);
  google.answer = () => new Response('{}', { status: 503 });
  await request('POST', article + '/index-check');
  let [check] = await settled(list => list[0]?.attempts === 1 && list[0].state === 'waiting');
  assert.equal(check.error, 'Search Console answered 503.');
  assert.ok(Date.parse(check.availableAt) - Date.now() > 30_000);

  google.answer = () => new Response('{}', { status: 403 });
  await request('POST', article + '/index-check');
  [check] = await settled(list => list[0]?.state === 'failed');
  assert.equal(check.error, 'The connected Google account cannot read sc-domain:slotwise.example.com in Search Console.');
  assert.equal(check.checks, 0);
});

test('another workspace cannot read or start the checks of a project', { timeout: 60000 }, async t => {
  const { request, path, article, created, beta, publish } = await start(t);
  await publish(created.contentHash);
  assert.equal((await request('GET', path + '/index-checks', undefined, beta)).status, 404);
  assert.equal((await request('POST', article + '/index-check', undefined, beta)).status, 404);
});
