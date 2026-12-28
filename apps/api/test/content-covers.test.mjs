import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { commonsApi } from '@ever-pinler/providers';
import { createApp } from '../dist/app.js';
import { ContentDeliverer } from '../dist/content-delivery.service.js';

const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const body = 'Salon no-shows cost a chair a full slot.\n\n## Deposits\n\n' + filler(320);
const meta = 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.';
const chairPage = 'https://commons.wikimedia.org/wiki/File:Salon_chair.jpg';

const file = (title, index, metadata = {}) => ({
  title: 'File:' + title,
  index,
  imageinfo: [{
    mime: 'image/jpeg', width: 4000, thumbwidth: 1200, thumbheight: 800,
    thumburl: 'https://upload.wikimedia.org/thumb/' + encodeURIComponent(title),
    descriptionurl: 'https://commons.wikimedia.org/wiki/File:' + title.replaceAll(' ', '_'),
    extmetadata: {
      LicenseShortName: { value: 'CC BY-SA 4.0' },
      LicenseUrl: { value: 'https://creativecommons.org/licenses/by-sa/4.0' },
      Artist: { value: 'Lena' },
      AttributionRequired: { value: 'true' },
      ImageDescription: { value: 'A salon chair by the window.' },
      ...metadata,
    },
  }],
});

// Stands in for Wikimedia Commons: a search answers with the listed files, a title with the file of that name.
function commons(t) {
  const native = globalThis.fetch;
  const stand = { files: [file('Salon chair.jpg', 1), file('Salon mirror.jpg', 2)], status: 200, asked: [] };
  globalThis.fetch = async (url, init) => {
    const address = new URL(String(url));
    if (address.origin + address.pathname !== commonsApi) return native(url, init);
    stand.asked.push(address.searchParams);
    if (stand.status !== 200) return new Response('busy', { status: stand.status });
    const title = address.searchParams.get('titles');
    if (title === null) return Response.json({ query: { pages: stand.files } });
    const found = stand.files.filter(page => page.title === title);
    if (!found.length) return Response.json({ query: { pages: [{ title, missing: true }] } });
    return Response.json({ query: { pages: found } });
  };
  t.after(() => { globalThis.fetch = native; });
  return stand;
}

async function start(t) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const stand = commons(t);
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
  return { app, request, path, article, created, stand, beta };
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

test('cover options search the words given, else the article query, and say when Commons is away', { timeout: 60000 },
  async t => {
    const { request, article, stand, beta } = await start(t);
    const found = await request('GET', article + '/cover-options');
    assert.equal(found.status, 200, JSON.stringify(found.body));
    assert.equal(found.body.query, 'salon no-shows');
    assert.deepEqual(found.body.images.map(image => image.title), ['Salon chair.jpg', 'Salon mirror.jpg']);
    assert.equal(found.body.images[0].description, 'A salon chair by the window.');
    assert.equal(found.body.images[0].page, chairPage);
    assert.equal(stand.asked.at(-1).get('gsrsearch'), 'salon no-shows filetype:bitmap');
    const asked = await request('GET', article + '/cover-options?q=' + encodeURIComponent('  empty chair '));
    assert.equal(asked.body.query, 'empty chair');
    assert.equal(stand.asked.at(-1).get('gsrsearch'), 'empty chair filetype:bitmap');
    const searches = stand.asked.length;
    assert.equal((await request('GET', article + '/cover-options?q=' + 'a'.repeat(201))).status, 400);
    assert.equal((await request('GET', article + '/cover-options', undefined, beta)).status, 404);
    assert.equal(stand.asked.length, searches);
    stand.status = 503;
    const away = await request('GET', article + '/cover-options');
    assert.equal(away.status, 503);
    assert.match(away.body.message, /Wikimedia Commons answered HTTP 503/);
  });

test('a cover is read again from Commons, needs an alt text and is a new version to approve', { timeout: 60000 },
  async t => {
    const { request, path, article, created, stand, beta } = await start(t);
    assert.equal(created.cover, null);
    const approved = await request('POST', article + '/approve', { contentHash: created.contentHash });
    assert.equal(approved.body.state, 'approved');
    const set = { revision: 1, page: chairPage, alt: '  An empty salon chair by the window ' };
    const covered = await request('PUT', article + '/cover', set);
    assert.equal(covered.status, 200, JSON.stringify(covered.body));
    assert.deepEqual(covered.body.cover, {
      source: 'commons', url: 'https://upload.wikimedia.org/thumb/Salon%20chair.jpg', width: 1200, height: 800,
      page: chairPage, title: 'Salon chair.jpg', license: 'CC BY-SA 4.0',
      licenseUrl: 'https://creativecommons.org/licenses/by-sa/4.0', creator: 'Lena', attributionRequired: true,
      credit: 'Photo: Lena, CC BY-SA 4.0, via Wikimedia Commons', alt: 'An empty salon chair by the window',
    });
    assert.equal(covered.body.revision, 2);
    assert.equal(covered.body.state, 'draft');
    assert.equal(covered.body.origin, 'manual');
    assert.notEqual(covered.body.contentHash, created.contentHash);
    assert.equal(stand.asked.at(-1).get('titles'), 'File:Salon chair.jpg');
    const versions = (await request('GET', article + '/versions')).body;
    assert.deepEqual(versions.map(version => version.cover?.title ?? null), ['Salon chair.jpg', null]);
    const again = await request('PUT', article + '/cover', { ...set, revision: 2 });
    assert.equal(again.body.revision, 2);
    assert.equal((await request('PUT', article + '/cover', set)).status, 409);
    const listed = (await request('GET', path + '/articles')).body;
    assert.equal(listed[0].cover.alt, 'An empty salon chair by the window');
    assert.equal((await request('PUT', article + '/cover', { ...set, revision: 2 }, beta)).status, 404);
  });

test('saving an article with an unchanged cover keeps its approval', { timeout: 60000 }, async t => {
  const { request, article } = await start(t);
  const covered = (await request('PUT', article + '/cover', { revision: 1, page: chairPage, alt: 'An empty chair' })).body;
  const approved = await request('POST', article + '/approve', { contentHash: covered.contentHash });
  assert.equal(approved.status, 200, JSON.stringify(approved.body));
  const untouched = await request('PATCH', article, { revision: 2 });
  assert.equal(untouched.status, 200, JSON.stringify(untouched.body));
  assert.deepEqual([untouched.body.revision, untouched.body.state, untouched.body.contentHash],
    [2, 'approved', covered.contentHash]);
});

test('a cover whose page, licence or alt text does not fit is refused and changes nothing', { timeout: 60000 },
  async t => {
    const { request, article, stand } = await start(t);
    stand.files.push(file('Shop only.jpg', 3, { LicenseShortName: { value: 'CC BY-NC 4.0' } }));
    const refusals = [
      [{ revision: 1, page: chairPage, alt: '   ' }, /Describe the cover image/],
      [{ revision: 1, page: chairPage, alt: 'x'.repeat(301) }, /Describe the cover image/],
      [{ revision: 1, page: 'https://example.com/wiki/File:Salon_chair.jpg', alt: 'A chair' }, /file page on Wikimedia/],
      [{ revision: 1, page: 'https://commons.wikimedia.org/wiki/File:Shop_only.jpg', alt: 'A chair' }, /cannot be a cover/],
      [{ revision: 1, page: 'https://commons.wikimedia.org/wiki/File:Gone.jpg', alt: 'A chair' }, /not on Wikimedia/],
      [{ revision: 1, page: chairPage, alt: 'A chair', license: 'CC0' }, /license should not exist/],
    ];
    for (const [input, message] of refusals) {
      const refused = await request('PUT', article + '/cover', input);
      assert.equal(refused.status, 400, JSON.stringify(input));
      assert.match(JSON.stringify(refused.body.message), message);
    }
    stand.status = 502;
    assert.equal((await request('PUT', article + '/cover', { revision: 1, page: chairPage, alt: 'A chair' })).status, 503);
    const unchanged = (await request('GET', article)).body;
    assert.equal(unchanged.revision, 1);
    assert.equal(unchanged.cover, null);
  });

test('removing the cover is a new version, and removing none changes nothing', { timeout: 60000 }, async t => {
  const { request, article, created } = await start(t);
  assert.equal((await request('DELETE', article + '/cover?revision=1')).body.revision, 1);
  await request('PUT', article + '/cover', { revision: 1, page: chairPage, alt: 'A chair', origin: 'agent' });
  assert.equal((await request('DELETE', article + '/cover?revision=1')).status, 409);
  assert.equal((await request('DELETE', article + '/cover')).status, 400);
  const removed = await request('DELETE', article + '/cover?revision=2');
  assert.equal(removed.status, 200, JSON.stringify(removed.body));
  assert.equal(removed.body.cover, null);
  assert.equal(removed.body.revision, 3);
  assert.equal(removed.body.origin, 'manual');
  assert.equal(removed.body.contentHash, created.contentHash);
  const versions = (await request('GET', article + '/versions')).body;
  assert.deepEqual(versions.map(version => version.origin), ['manual', 'agent', 'manual']);
});

test('a published cover reaches the content API, its structured data and the webhooks', { timeout: 60000 }, async t => {
  const { app, request, path, article } = await start(t);
  const site = await receiver(t);
  process.env.PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS = 'true';
  t.after(() => { delete process.env.PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS; });
  await request('POST', path + '/webhooks', { url: site.url });
  const covered = (await request('PUT', article + '/cover', { revision: 1, page: chairPage, alt: 'An empty salon chair' }))
    .body;
  const image = { '@type': 'ImageObject', url: 'https://upload.wikimedia.org/thumb/Salon%20chair.jpg', width: 1200,
    height: 800, creditText: 'Photo: Lena, CC BY-SA 4.0, via Wikimedia Commons', acquireLicensePage: chairPage,
    license: 'https://creativecommons.org/licenses/by-sa/4.0' };
  assert.deepEqual(covered.jsonLd.image, image);
  await request('POST', article + '/approve', { contentHash: covered.contentHash });
  await request('POST', article + '/publish', { contentHash: covered.contentHash });
  const read = (await request('GET', path + '/published/' + covered.slug)).body;
  assert.equal(read.cover.alt, 'An empty salon chair');
  assert.deepEqual(read.jsonLd.image, image);
  assert.equal((await request('GET', path + '/published')).body[0].cover.title, 'Salon chair.jpg');
  const deliverer = app.get(ContentDeliverer);
  for (let attempt = 0; attempt < 200 && !site.received.length; attempt++) {
    await deliverer.wake();
    await delay(50);
  }
  assert.equal(site.received[0].article.cover.credit, 'Photo: Lena, CC BY-SA 4.0, via Wikimedia Commons');
  await request('DELETE', article + '/cover?revision=' + covered.revision);
  assert.equal((await request('GET', path + '/published/' + covered.slug)).body.cover.alt, 'An empty salon chair');
});
