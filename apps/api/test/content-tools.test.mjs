import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { createApp } from '../dist/app.js';
import { ContentDeliverer } from '../dist/content-delivery.service.js';

const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const body = 'Salon no-shows cost a chair a full slot.\n\n## Deposits\n\n' + filler(320);
const meta = 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.';
const calculator = '<label>Empty chairs a week <input id="c" type="number" value="4"></label>'
  + '<button type="button" id="go">Work it out</button><p id="o"></p>'
  + '<script>go.onclick = () => { o.textContent = "About " + Number(c.value) * 35 * 52 + " a year"; };</script>';

async function start(t) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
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
  const project = (await request('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com' })).body;
  const path = '/projects/' + project.id + '/content';
  const added = await request('POST', path + '/headlines', { headlines: [
    { headline: 'How to cut no-shows at a salon', keyword: 'salon no-shows' },
  ] });
  const headline = added.body.inserted[0].id;
  const created = (await request('POST', path + '/headlines/' + headline + '/article',
    { metaDescription: meta, markdown: body })).body;
  const article = path + '/articles/' + created.id;
  return { app, request, path, article, created, beta };
}

async function receiver(t) {
  const received = [];
  const server = createServer((request, response) => {
    let text = '';
    request.on('data', (chunk) => { text += chunk; });
    request.on('end', () => {
      received.push(JSON.parse(text));
      response.writeHead(200);
      response.end();
    });
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => server.close());
  return { url: 'http://127.0.0.1:' + server.address().port + '/pinler', received };
}

test('a mini-tool is a new version with its own checks, and can be removed', { timeout: 60000 }, async t => {
  const { request, path, article, created, beta } = await start(t);
  const tool = { revision: 1, title: 'No-show cost calculator', html: calculator };
  assert.equal((await request('PUT', article + '/tool', tool, beta)).status, 404);
  assert.equal((await request('PUT', article + '/tool', { ...tool, revision: 2 })).status, 409);
  assert.equal((await request('PUT', article + '/tool', { ...tool, height: 90 })).status, 400);
  const long = await request('PUT', article + '/tool', { ...tool, html: 'x'.repeat(100001) });
  assert.deepEqual([long.status, long.body.message], [400, ['Keep the mini-tool between 1 and 100,000 characters.']]);

  const set = await request('PUT', article + '/tool', tool);
  assert.equal(set.status, 200, JSON.stringify(set.body));
  assert.deepEqual(set.body.tool, { title: 'No-show cost calculator', html: calculator, height: 480 });
  assert.ok(set.body.toolPage.startsWith('<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy"'));
  assert.ok(set.body.toolPage.endsWith('<body>' + calculator + '</body></html>'));
  assert.deepEqual([set.body.revision, set.body.origin, set.body.state, set.body.toolTitle],
    [2, 'manual', 'draft', 'No-show cost calculator']);
  assert.notEqual(set.body.contentHash, created.contentHash);
  assert.ok(!set.body.checks.some(check => check.code.startsWith('tool-')));
  const listed = (await request('GET', path + '/articles')).body[0];
  assert.equal(listed.toolTitle, 'No-show cost calculator');
  assert.equal(listed.tool, undefined);
  const versions = (await request('GET', article + '/versions')).body;
  assert.deepEqual(versions.map(version => version.toolTitle), ['No-show cost calculator', null]);
  assert.equal(versions[0].tool, undefined);
  assert.equal((await request('GET', article + '/versions/2')).body.tool.html, calculator);

  const online = await request('PUT', article + '/tool', { revision: 2, title: 'Rates', html: '<script>fetch("/rates")</script>',
    height: 300, origin: 'agent' });
  assert.equal(online.body.origin, 'agent');
  assert.deepEqual(online.body.checks.filter(check => check.code.startsWith('tool-')), [{ code: 'tool-network',
    severity: 'blocking', message: 'The mini-tool calls the network (fetch), which its frame blocks. A tool works only with what the visitor enters.' }]);
  const refused = await request('POST', article + '/approve', { contentHash: online.body.contentHash });
  assert.notEqual(refused.status, 200);

  await request('PUT', path + '/settings', { excludedCompetitors: ['Bookfast'], avoid: [] });
  const named = await request('PUT', article + '/tool', { revision: 3, title: 'Cheaper than Bookfast', html: calculator });
  assert.ok(named.body.checks.some(check => check.code === 'excluded-competitor'));

  const removed = await request('DELETE', article + '/tool?revision=4');
  assert.equal(removed.status, 200, JSON.stringify(removed.body));
  assert.deepEqual([removed.body.revision, removed.body.tool, removed.body.toolTitle, removed.body.toolPage], [5, null, null, null]);
  assert.equal(removed.body.contentHash, created.contentHash);
  const again = await request('DELETE', article + '/tool?revision=5');
  assert.equal(again.body.revision, 5);
});

test('saving an article with an unchanged mini-tool keeps its approval', { timeout: 60000 }, async t => {
  const { request, article } = await start(t);
  const tool = { revision: 1, title: 'No-show cost calculator', html: calculator, height: 300 };
  const set = (await request('PUT', article + '/tool', tool)).body;
  const approved = await request('POST', article + '/approve', { contentHash: set.contentHash });
  assert.equal(approved.status, 200, JSON.stringify(approved.body));
  const untouched = await request('PATCH', article, { revision: 2 });
  assert.equal(untouched.status, 200, JSON.stringify(untouched.body));
  assert.deepEqual([untouched.body.revision, untouched.body.state, untouched.body.contentHash], [2, 'approved', set.contentHash]);
  const same = await request('PUT', article + '/tool', { ...tool, revision: 2 });
  assert.deepEqual([same.body.revision, same.body.state], [2, 'approved']);
});

test('a published mini-tool reaches the content API, the webhooks and the export', { timeout: 60000 }, async t => {
  const { app, request, path, article } = await start(t);
  const site = await receiver(t);
  process.env.PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS = 'true';
  t.after(() => { delete process.env.PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS; });
  await request('POST', path + '/webhooks', { url: site.url });
  const set = (await request('PUT', article + '/tool', { revision: 1, title: 'No-show cost calculator', html: calculator,
    height: 520 })).body;
  assert.equal((await request('POST', article + '/approve', { contentHash: set.contentHash })).status, 200);
  assert.equal((await request('POST', article + '/publish', { contentHash: set.contentHash })).status, 200);
  const read = (await request('GET', path + '/published/' + set.slug)).body;
  assert.deepEqual(read.tool, { title: 'No-show cost calculator', html: calculator, height: 520 });
  const [intro, rest] = read.html.split('<figure class="pinler-tool">');
  assert.equal(intro, '<p>Salon no-shows cost a chair a full slot.</p>\n');
  assert.match(rest, /^<iframe sandbox="allow-scripts" srcdoc="&lt;!doctype html&gt;/);
  assert.match(rest, /title="No-show cost calculator" width="100%" height="520"/);
  assert.doesNotMatch(read.html, /<script/);
  assert.equal((await request('GET', path + '/published')).body[0].toolTitle, 'No-show cost calculator');
  const deliverer = app.get(ContentDeliverer);
  for (let attempt = 0; attempt < 200 && !site.received.length; attempt++) {
    await deliverer.wake();
    await delay(50);
  }
  assert.equal(site.received[0].article.tool.height, 520);
  assert.match(site.received[0].article.html, /<figure class="pinler-tool"><iframe sandbox="allow-scripts"/);
  const exported = (await request('GET', path + '/export')).body;
  assert.equal(exported.articles[0].tool.title, 'No-show cost calculator');
  assert.deepEqual(exported.articles[0].versions.map(version => version.tool?.height ?? null), [null, 520]);
});
