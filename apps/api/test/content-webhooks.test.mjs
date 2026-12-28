import assert from 'node:assert/strict';
import { createHmac, randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ContentDeliverer } from '../dist/content-delivery.service.js';
import { ResearchDatabase } from '../dist/database.js';
import { contentDeliveries } from '../dist/schema.js';

const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const body = 'Salon no-shows cost a chair a full slot.\n\n## Reminders\n\n' + filler(320);
const meta = 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.';

async function receiver(t) {
  const received = [];
  const answers = [];
  const server = createServer((request, response) => {
    let text = '';
    request.on('data', (chunk) => { text += chunk; });
    request.on('end', () => {
      received.push({ headers: request.headers, body: text });
      response.writeHead(answers.shift() ?? 200);
      response.end();
    });
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => server.close());
  return { url: 'http://127.0.0.1:' + server.address().port + '/pinler', received, answers };
}

async function start(t) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS;
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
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
  await request('POST', path + '/articles/' + created.id + '/approve', { contentHash: created.contentHash });
  const deliverer = app.get(ContentDeliverer);
  async function settled(webhookId, count, done) {
    for (let attempt = 0; attempt < 200; attempt++) {
      await deliverer.wake();
      const list = (await request('GET', path + '/webhooks/' + webhookId + '/deliveries')).body;
      if (list.length === count && done(list[0])) return list;
      await delay(50);
    }
    throw new Error('The delivery did not settle.');
  }
  const db = app.get(ResearchDatabase).db;
  return { request, beta, path, project, created, article: path + '/articles/' + created.id, settled, db };
}

test('a webhook address must be HTTPS without a login, unless the operator allows private hosts', { timeout: 60000 }, async t => {
  const { request, beta, path } = await start(t);
  const add = (url, token) => request('POST', path + '/webhooks', { url }, token);
  assert.equal((await add('https://hooks.example.com/pinler', beta)).status, 404);
  assert.equal((await add('ftp://hooks.example.com/pinler')).status, 400);
  assert.equal((await add('http://hooks.example.com/pinler')).status, 400);
  assert.equal((await add('not an address')).status, 400);
  const login = await add('https://user:secret@hooks.example.com/pinler');
  assert.equal(login.status, 400);
  assert.match(login.body.message, /signs every request/);
  const created = await add('https://hooks.example.com/pinler');
  assert.equal(created.status, 201);
  assert.match(created.body.secret, /^whsec_[A-Za-z0-9_-]{43}$/);
  const listed = await request('GET', path + '/webhooks');
  assert.deepEqual(listed.body.map(hook => [hook.url, hook.enabled, hook.secret]),
    [['https://hooks.example.com/pinler', true, undefined]]);
  process.env.PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS = 'true';
  assert.equal((await add('http://127.0.0.1:9/pinler')).status, 201);
  for (let index = 0; index < 8; index++) await add('https://hooks.example.com/' + index);
  const full = await add('https://hooks.example.com/full');
  assert.equal(full.status, 409);
  assert.match(full.body.message, /at most 10 webhooks/);
});

test('publish events reach the site signed, and a failed one is tried again', { timeout: 60000 }, async t => {
  const { request, beta, path, created, article, settled } = await start(t);
  const site = await receiver(t);
  process.env.PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS = 'true';
  const hook = (await request('POST', path + '/webhooks', { url: site.url })).body;
  await request('PATCH', path + '/site', { articleAddress: 'https://slotwise.example.com/blog/{slug}' });
  const address = 'https://slotwise.example.com/blog/how-to-cut-no-shows-at-a-salon';
  site.answers.push(500);
  await request('POST', article + '/publish', { contentHash: created.contentHash });
  const [failed] = await settled(hook.id, 1, (delivery) => delivery.attempts === 1 && delivery.state === 'queued');
  assert.deepEqual([failed.event, failed.revision, failed.responseStatus, failed.error, failed.articleTitle],
    ['article.published', 1, 500, 'The site answered 500.', 'How to cut no-shows at a salon']);
  assert.ok(new Date(failed.availableAt) > new Date(failed.updatedAt));
  assert.equal(site.received.length, 1);

  assert.equal((await request('POST', path + '/deliveries/' + failed.id + '/retry', undefined, beta)).status, 404);
  const retried = await request('POST', path + '/deliveries/' + failed.id + '/retry');
  assert.deepEqual([retried.body.state, retried.body.attempts, retried.body.error], ['queued', 0, null]);
  const [delivered] = await settled(hook.id, 1, (delivery) => delivery.state === 'delivered');
  assert.deepEqual([delivered.responseStatus, delivered.attempts], [200, 1]);
  assert.ok(delivered.deliveredAt);

  const sent = site.received[1];
  const [, timestamp, signature] = /^t=(\d+),v1=([a-f0-9]{64})$/.exec(sent.headers['pinler-signature']);
  const expected = createHmac('sha256', hook.secret).update(timestamp + '.' + sent.body).digest('hex');
  assert.equal(signature, expected);
  assert.equal(sent.headers['pinler-event'], 'article.published');
  assert.equal(sent.headers['pinler-delivery'], failed.id);
  assert.equal(site.received[0].headers['pinler-delivery'], failed.id);
  const event = JSON.parse(sent.body);
  assert.deepEqual([event.id, event.event, event.article.slug, event.article.revision, event.article.markdown],
    [failed.id, 'article.published', 'how-to-cut-no-shows-at-a-salon', 1, body]);
  assert.match(event.article.html, /^<p>Salon no-shows cost a chair a full slot\.<\/p>\n<h2>Reminders<\/h2>/);
  assert.equal(event.article.url, address);
  assert.equal(event.article.cover, null);
  assert.equal(event.article.kind, 'article');

  await request('POST', article + '/unpublish');
  const [taken] = await settled(hook.id, 2, (delivery) => delivery.state === 'delivered');
  assert.equal(taken.event, 'article.unpublished');
  assert.deepEqual(JSON.parse(site.received[2].body).article,
    { id: created.id, kind: 'article', slug: 'how-to-cut-no-shows-at-a-salon', url: address, revision: 1 });

  const off = await request('PATCH', path + '/webhooks/' + hook.id, { enabled: false });
  assert.equal(off.body.enabled, false);
  await request('POST', article + '/publish', { contentHash: created.contentHash });
  assert.equal((await request('GET', path + '/webhooks/' + hook.id + '/deliveries')).body.length, 2);
  const refused = await request('POST', path + '/deliveries/' + taken.id + '/retry');
  assert.equal(refused.status, 409);

  const removed = await request('DELETE', path + '/webhooks/' + hook.id);
  assert.deepEqual([removed.status, removed.body.enabled], [200, false]);
  assert.deepEqual((await request('GET', path + '/webhooks')).body, []);
  assert.equal((await request('GET', path + '/webhooks/' + hook.id + '/deliveries')).status, 404);
  assert.equal(site.received.length, 3);
});

test('a delivery that keeps failing waits longer each time, then stops after six attempts', { timeout: 60000 }, async t => {
  const { request, path, created, article, settled, db } = await start(t);
  const site = await receiver(t);
  process.env.PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS = 'true';
  const hook = (await request('POST', path + '/webhooks', { url: site.url })).body;
  for (let index = 0; index < 6; index++) site.answers.push(503);
  await request('POST', article + '/publish', { contentHash: created.contentHash });
  const minutes = [];
  for (let attempt = 1; attempt < 6; attempt++) {
    const [waiting] = await settled(hook.id, 1, (delivery) => delivery.attempts === attempt && delivery.state === 'queued');
    const wait = Date.parse(waiting.availableAt) - Date.parse(waiting.updatedAt);
    minutes.push(Math.round(wait / 60_000));
    await db.update(contentDeliveries).set({ availableAt: new Date(0) }).where(eq(contentDeliveries.id, waiting.id));
  }
  assert.deepEqual(minutes, [1, 5, 30, 120, 720]);
  const [failed] = await settled(hook.id, 1, (delivery) => delivery.state === 'failed');
  assert.deepEqual([failed.attempts, failed.responseStatus, failed.error], [6, 503, 'The site answered 503.']);
  assert.equal(site.received.length, 6);
  const again = await request('POST', path + '/deliveries/' + failed.id + '/retry');
  assert.deepEqual([again.body.state, again.body.attempts], ['queued', 0]);
});

test('a site on a private address is refused unless the operator allows it', { timeout: 60000 }, async t => {
  const { request, path, created, article, settled } = await start(t);
  const site = await receiver(t);
  process.env.PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS = 'true';
  const hook = (await request('POST', path + '/webhooks', { url: site.url })).body;
  delete process.env.PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS;
  await request('POST', article + '/publish', { contentHash: created.contentHash });
  const [refused] = await settled(hook.id, 1, (delivery) => delivery.attempts === 1 && delivery.state === 'queued');
  assert.equal(refused.error, 'The site must resolve exclusively to public internet addresses.');
  assert.equal(refused.responseStatus, null);
  assert.equal(site.received.length, 0);
});
