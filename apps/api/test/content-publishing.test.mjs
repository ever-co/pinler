import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { test } from 'node:test';
import { Reflector } from '@nestjs/core';
import { IntegrationAccess } from '../dist/access.js';
import { createApp } from '../dist/app.js';
import { ContentPublishingController } from '../dist/content-publishing.controller.js';

const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const body = 'Salon no-shows cost a chair a full slot.\n\n## Reminders\n\n' + filler(320);
const meta = 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.';

async function start(t) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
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
  return { request, beta, path, project, created, article: path + '/articles/' + created.id };
}

test('a site reads the article as HTML with the nofollow choice applied', { timeout: 60000 }, async t => {
  const { request, path, article } = await start(t);
  const linked = body + '\n\nSee [pricing](https://slotwise.example.com/pricing) and [the study](https://research.example/no-shows).';
  const edited = (await request('PATCH', article, { revision: 1, markdown: linked })).body;
  await request('POST', article + '/approve', { contentHash: edited.contentHash });
  await request('POST', article + '/publish', { contentHash: edited.contentHash });
  const read = () => request('GET', path + '/published/how-to-cut-no-shows-at-a-salon');
  const before = (await read()).body;
  assert.equal(before.markdown, linked);
  assert.match(before.html, /<h2>Reminders<\/h2>/);
  assert.doesNotMatch(before.html, /rel=/);

  await request('PUT', path + '/settings', { nofollowExternalLinks: true });
  const after = (await read()).body;
  assert.match(after.html, /<a href="https:\/\/slotwise\.example\.com\/pricing">pricing<\/a>/);
  assert.match(after.html, /<a href="https:\/\/research\.example\/no-shows" rel="nofollow">the study<\/a>/);
});

test('a site reads only the revision that was approved and published', { timeout: 60000 }, async t => {
  const { request, beta, path, created, article } = await start(t);
  const publish = (contentHash, token) => request('POST', article + '/publish', { contentHash }, token);
  assert.equal((await publish(created.contentHash, beta)).status, 404);
  const unapproved = await publish(created.contentHash);
  assert.equal(unapproved.status, 409);
  assert.match(unapproved.body.message, /Approve this version/);
  await request('POST', article + '/approve', { contentHash: created.contentHash });
  assert.equal((await publish('f'.repeat(64))).status, 409);
  const published = await publish(created.contentHash);
  assert.equal(published.status, 200);
  assert.equal(published.body.publishedRevision, 1);
  assert.ok(published.body.publishedAt);
  assert.equal(published.body.jsonLd.datePublished, published.body.publishedAt);
  const again = await publish(created.contentHash);
  assert.equal(again.body.publishedAt, published.body.publishedAt);

  const listed = await request('GET', path + '/published');
  assert.deepEqual(listed.body.map(item => [item.slug, item.revision, item.markdown]),
    [['how-to-cut-no-shows-at-a-salon', 1, undefined]]);
  const read = await request('GET', path + '/published/how-to-cut-no-shows-at-a-salon');
  assert.equal(read.body.markdown, body);
  assert.equal(read.body.jsonLd.keywords, 'salon no-shows');
  assert.equal(read.body.cover, null);
  assert.equal(read.body.jsonLd.image, undefined);
  assert.equal((await request('GET', path + '/published', undefined, beta)).status, 404);

  const edited = await request('PATCH', article, { revision: 1, slug: 'salon-no-shows', markdown: body + '\n\nOne more line.' });
  assert.deepEqual([edited.body.state, edited.body.publishedRevision], ['draft', 1]);
  const stillFirst = await request('GET', path + '/published/how-to-cut-no-shows-at-a-salon');
  assert.equal(stillFirst.body.markdown, body);
  assert.equal((await request('GET', path + '/published/salon-no-shows')).status, 404);
  assert.equal((await publish(edited.body.contentHash)).status, 409);
  await request('POST', article + '/approve', { contentHash: edited.body.contentHash });
  const second = await publish(edited.body.contentHash);
  assert.equal(second.body.publishedRevision, 2);
  assert.equal((await request('GET', path + '/published/how-to-cut-no-shows-at-a-salon')).status, 404);
  assert.match((await request('GET', path + '/published/salon-no-shows')).body.markdown, /One more line/);

  const withdrawn = await request('POST', article + '/unpublish');
  assert.equal(withdrawn.status, 200);
  assert.deepEqual([withdrawn.body.publishedRevision, withdrawn.body.publishedAt, withdrawn.body.state],
    [null, null, 'approved']);
  assert.deepEqual((await request('GET', path + '/published')).body, []);
  assert.equal((await request('POST', article + '/unpublish')).status, 200);
});

test('integration keys with read access reach only the published content', () => {
  const reflector = new Reflector();
  const grant = (handler) => reflector.get(IntegrationAccess, ContentPublishingController.prototype[handler]);
  assert.equal(grant('published'), 'read');
  assert.equal(grant('publishedBySlug'), 'read');
  assert.equal(grant('publish'), undefined);
  assert.equal(grant('unpublish'), undefined);
});
