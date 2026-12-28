import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';
import { createApp } from '../dist/app.js';

const videoSearch = {
  search_metadata: { id: 'b'.repeat(24), status: 'Success', created_at: '2026-12-08 09:00:00 UTC' },
  video_results: [
    { title: 'Reminder texts that work', link: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ', length: '12:04',
      published_date: '2 years ago', views: 48210, channel: { name: 'Salon Owners Club', link: 'https://www.youtube.com/@salonowners' } },
    { title: 'Deposits explained', link: 'https://youtu.be/aaaaaaaaaaa', channel: { name: 'Acme Salons' } },
  ],
};

const oembed = {
  dQw4w9WgXcQ: { title: 'Reminder texts that work', author_name: 'Salon Owners Club', author_url: 'https://www.youtube.com/@salonowners' },
  bbbbbbbbbbb: { title: 'Why Acme Salons beats the rest', author_name: 'Hair Weekly' },
};

async function start(t) {
  const tokens = { alpha: randomBytes(32).toString('hex'), beta: randomBytes(32).toString('hex') };
  process.env.PINLER_API_KEYS = JSON.stringify(tokens);
  process.env.PINLER_DATA_DIR = 'memory://';
  process.env.SERPAPI_KEY = 'fixture-only';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  t.after(() => { delete process.env.SERPAPI_KEY; });
  const http = globalThis.fetch.bind(globalThis);
  const supplier = [];
  t.mock.method(globalThis, 'fetch', async (target, init) => {
    const url = new URL(target);
    if (url.hostname === '127.0.0.1') return http(target, init);
    supplier.push(url.origin + url.pathname);
    if (url.origin === 'https://serpapi.com') return Response.json(videoSearch);
    assert.equal(url.origin + url.pathname, 'https://www.youtube.com/oembed');
    const id = new URL(url.searchParams.get('url')).searchParams.get('v');
    if (!oembed[id]) return new Response('Not Found', { status: 404 });
    return Response.json(oembed[id]);
  });
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const base = (await app.getUrl()) + '/v1';
  async function api(method, path, body, tenant = 'alpha') {
    const headers = { authorization: 'Bearer ' + tokens[tenant], 'content-type': 'application/json' };
    const response = await http(base + path, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, body: await response.json() };
  }
  const project = (await api('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com', market: 'GB' })).body;
  const path = '/projects/' + project.id;
  await api('PUT', path + '/content/settings', { excludedCompetitors: ['Acme Salons'] });
  return { api, path, supplier };
}

async function finishedRun(api, path, request) {
  const started = await api('POST', path + '/runs', request);
  assert.equal(started.status, 202, JSON.stringify(started.body));
  for (let attempt = 0; attempt < 150; attempt++) {
    const { body } = await api('GET', path + '/runs/' + started.body.id);
    if (body.status === 'completed' || body.status === 'failed') return body;
    await sleep(100);
  }
  assert.fail('The video search did not finish.');
}

test('a finished video search lists its videos and marks the ones from an excluded competitor', { timeout: 90_000 }, async t => {
  const { api, path, supplier } = await start(t);
  const options = (runId, tenant) => api('GET', path + '/content/video-options?run=' + runId, undefined, tenant);
  const run = await finishedRun(api, path, { providerId: 'serpapi', capability: 'videos', input: { query: 'salon reminders' } });
  assert.equal(run.status, 'completed', run.error);
  assert.deepEqual(supplier, ['https://serpapi.com/search.json']);

  const listed = await options(run.id);
  assert.equal(listed.status, 200, JSON.stringify(listed.body));
  assert.deepEqual([listed.body.runId, listed.body.query], [run.id, 'salon reminders']);
  const [first, second] = listed.body.videos;
  assert.deepEqual(first, { videoId: 'dQw4w9WgXcQ', address: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ',
    title: 'Reminder texts that work', channel: 'Salon Owners Club', channelUrl: 'https://www.youtube.com/@salonowners',
    thumbnail: 'https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg', length: '12:04', published: '2 years ago', views: 48210,
    excludedCompetitor: null });
  assert.deepEqual([second.address, second.channel, second.excludedCompetitor],
    ['https://www.youtube.com/watch?v=aaaaaaaaaaa', 'Acme Salons', 'Acme Salons']);

  assert.equal((await options(run.id, 'beta')).status, 404);
  assert.equal((await api('GET', path + '/content/video-options?run=not-a-run')).status, 400);
  const other = await finishedRun(api, path, { providerId: 'page-audit', capability: 'audit', input: { url: 'https://127.0.0.1:9/' } });
  assert.match((await options(other.id)).body.message, /not a video search/);
});

test('a pasted address is read from YouTube, and a missing or foreign one is refused', { timeout: 60_000 }, async t => {
  const { api, path, supplier } = await start(t);
  const lookup = (address, tenant) => api('GET', path + '/content/video-lookup?url=' + encodeURIComponent(address), undefined, tenant);
  const found = await lookup('https://youtu.be/dQw4w9WgXcQ?t=42');
  assert.equal(found.status, 200, JSON.stringify(found.body));
  assert.deepEqual(found.body, { videoId: 'dQw4w9WgXcQ', address: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ',
    title: 'Reminder texts that work', channel: 'Salon Owners Club', channelUrl: 'https://www.youtube.com/@salonowners',
    thumbnail: 'https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg', length: null, published: null, views: null,
    excludedCompetitor: null });
  assert.equal((await lookup('https://www.youtube.com/watch?v=bbbbbbbbbbb')).body.excludedCompetitor, 'Acme Salons');
  const missing = await lookup('https://www.youtube.com/watch?v=ccccccccccc');
  assert.deepEqual([missing.status, missing.body.message],
    [400, 'YouTube has no public video at this address. Check it, or choose another video.']);
  const calls = supplier.length;
  assert.equal((await lookup('https://vimeo.com/123456')).status, 400);
  assert.equal((await api('GET', path + '/content/video-lookup')).status, 400);
  assert.equal((await lookup('https://youtu.be/dQw4w9WgXcQ?x=' + 'a'.repeat(2000))).status, 400);
  assert.equal((await lookup('https://youtu.be/dQw4w9WgXcQ', 'beta')).status, 404);
  assert.equal(supplier.length, calls);
});
