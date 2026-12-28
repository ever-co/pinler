import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ContentIndexer } from '../dist/content-indexing.service.js';
import { ResearchDatabase } from '../dist/database.js';
import { contentIndexPings } from '../dist/schema.js';

const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const body = 'Salon no-shows cost a chair a full slot.\n\n## Reminders\n\n' + filler(320);
const meta = 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.';
const blog = 'https://slotwise.example.com/blog/';

// Stands in for the IndexNow endpoint. Each request takes the next queued answer, or 200.
async function endpoint(t) {
  const received = [];
  const answers = [];
  const server = createServer((request, response) => {
    let text = '';
    request.on('data', (chunk) => { text += chunk; });
    request.on('end', () => {
      received.push(JSON.parse(text));
      response.writeHead(answers.shift() ?? 200);
      response.end();
    });
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => server.close());
  process.env.PINLER_INDEXNOW_ENDPOINT = 'http://127.0.0.1:' + server.address().port + '/indexnow';
  return { received, answers };
}

async function start(t) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const engines = await endpoint(t);
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, payload, token = alpha) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' },
      body: payload === undefined ? undefined : JSON.stringify(payload) });
    const text = await response.text();
    return { status: response.status, body: text ? JSON.parse(text) : undefined };
  }
  const project = (await request('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com' })).body;
  const path = '/projects/' + project.id + '/content';
  const added = await request('POST', path + '/headlines', { headlines: [
    { headline: 'How to cut no-shows at a salon', keyword: 'salon no-shows' },
  ] });
  const created = (await request('POST', path + '/headlines/' + added.body.inserted[0].id + '/article',
    { metaDescription: meta, markdown: body })).body;
  const article = path + '/articles/' + created.id;
  await request('POST', article + '/approve', { contentHash: created.contentHash });
  const indexer = app.get(ContentIndexer);
  async function settled(count, done) {
    for (let attempt = 0; attempt < 200; attempt++) {
      await indexer.wake();
      const list = (await request('GET', path + '/index-pings')).body;
      const finished = list.length === count && list.every(done);
      if (finished) return list;
      await delay(50);
    }
    throw new Error('The IndexNow submissions did not settle.');
  }
  const db = app.get(ResearchDatabase).db;
  return { request, beta, path, article, created, engines, settled, db };
}

test('publishing tells IndexNow the article address, and a changed slug sends the old one too', { timeout: 60000 }, async t => {
  const { request, beta, path, article, created, engines, settled } = await start(t);
  const publish = (contentHash) => request('POST', article + '/publish', { contentHash });
  await publish(created.contentHash);
  await request('POST', article + '/unpublish');
  assert.deepEqual((await request('GET', path + '/index-pings')).body, []);

  const site = (await request('PATCH', path + '/site', { articleAddress: blog + '{slug}', indexNow: true })).body;
  await publish(created.contentHash);
  const [sent] = await settled(1, (ping) => ping.state === 'sent');
  assert.deepEqual([sent.event, sent.url, sent.responseStatus, sent.articleTitle, sent.attempts],
    ['article.published', blog + 'how-to-cut-no-shows-at-a-salon', 200, 'How to cut no-shows at a salon', 1]);
  assert.deepEqual(engines.received, [{ host: 'slotwise.example.com', key: site.indexNowKey,
    keyLocation: 'https://slotwise.example.com/' + site.indexNowKey + '.txt', urlList: [sent.url] }]);
  assert.equal((await request('GET', path + '/index-pings', undefined, beta)).status, 404);

  const edited = (await request('PATCH', article, { revision: 1, slug: 'salon-no-shows' })).body;
  await request('POST', article + '/approve', { contentHash: edited.contentHash });
  await publish(edited.contentHash);
  const moved = await settled(3, (ping) => ping.state === 'sent');
  assert.deepEqual(moved.slice(0, 2).map(ping => ping.url).sort(),
    [blog + 'how-to-cut-no-shows-at-a-salon', blog + 'salon-no-shows']);

  await request('POST', article + '/unpublish');
  const [gone] = await settled(4, (ping) => ping.state === 'sent');
  assert.deepEqual([gone.event, gone.url], ['article.unpublished', blog + 'salon-no-shows']);
  assert.equal(engines.received.length, 4);
});

test('a missing key file is tried again, a refused address is not, and turning IndexNow off stops both', { timeout: 60000 }, async t => {
  const { request, beta, path, article, created, engines, settled, db } = await start(t);
  await request('PATCH', path + '/site', { articleAddress: blog + '{slug}', indexNow: true });
  engines.answers.push(403);
  await request('POST', article + '/publish', { contentHash: created.contentHash });
  const [waiting] = await settled(1, (ping) => ping.state === 'queued' && ping.attempts === 1);
  assert.equal(waiting.responseStatus, 403);
  assert.match(waiting.error, /did not find the key at https:\/\/slotwise\.example\.com\/[a-f0-9]{32}\.txt/);
  assert.ok(new Date(waiting.availableAt) > new Date(waiting.updatedAt));

  const retry = (token) => request('POST', path + '/index-pings/' + waiting.id + '/retry', undefined, token);
  assert.equal((await retry(beta)).status, 404);
  const again = await retry();
  assert.deepEqual([again.status, again.body.state, again.body.attempts, again.body.error], [200, 'queued', 0, null]);
  await settled(1, (ping) => ping.state === 'sent');

  engines.answers.push(422);
  await request('POST', article + '/unpublish');
  const [refused] = await settled(2, (ping) => ping.state !== 'queued' && ping.state !== 'sending');
  assert.deepEqual([refused.state, refused.responseStatus], ['failed', 422]);
  assert.match(refused.error, /not on the host of the key/);

  engines.answers.push(429);
  await request('POST', article + '/publish', { contentHash: created.contentHash });
  const [slowed] = await settled(3, (ping) => ping.state !== 'sending' && ping.attempts > 0);
  assert.deepEqual([slowed.state, slowed.responseStatus], ['queued', 429]);
  await request('PATCH', path + '/site', { indexNow: false });
  await db.update(contentIndexPings).set({ availableAt: new Date(0) }).where(eq(contentIndexPings.id, slowed.id));
  const [stopped] = await settled(3, (ping) => ping.state !== 'queued' && ping.state !== 'sending');
  assert.deepEqual([stopped.id, stopped.state, stopped.error],
    [slowed.id, 'failed', 'IndexNow was turned off. Turn it on and send the address again.']);
  const off = await request('POST', path + '/index-pings/' + refused.id + '/retry');
  assert.equal(off.status, 409);
  assert.match(off.body.message, /Turn IndexNow on/);
  assert.equal(engines.received.length, 4);
});
