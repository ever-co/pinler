import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';
import { createApp } from '../dist/app.js';

const longTitle = 'Salon and spa owners in three large cities compare deposits, reminder texts and waiting lists after a year of no-shows '
  + 'that cost the average shop more than a week of bookings';
const newsSearch = {
  search_metadata: { id: 'c'.repeat(24), status: 'Success', created_at: '2026-12-08 09:00:00 UTC' },
  news_results: [
    { title: 'Salons add deposits as no-shows climb', link: 'https://news.example.com/salons-deposits',
      source: { name: 'Example News' }, iso_date: '2026-12-07T08:00:00Z' },
    { title: 'Acme Salons opens its hundredth shop', link: 'https://trade.example.org/acme', source: { name: 'Trade Weekly' } },
    { title: 'Booking software roundup', link: 'https://acmesalons.example.net/roundup', source: { name: 'Acme Salons' } },
    { title: longTitle, link: 'https://city.example.com/no-shows' },
  ],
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
    supplier.push(url.searchParams.get('engine'));
    if (url.searchParams.get('engine') === 'google_news') return Response.json(newsSearch);
    return Response.json({ search_metadata: { id: 'd'.repeat(24), status: 'Success' }, video_results: [] });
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
  await api('PUT', path + '/content/settings', { excludedCompetitors: ['Acme Salons'], avoid: ['celebrity'] });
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
  assert.fail('The search did not finish.');
}

test('a finished news search lists its stories, marks excluded ones and plans a story once', { timeout: 90_000 }, async t => {
  const { api, path, supplier } = await start(t);
  const run = await finishedRun(api, path, { providerId: 'serpapi', capability: 'news', input: { query: 'salon no-shows' } });
  assert.equal(run.status, 'completed', run.error);
  assert.deepEqual(supplier, ['google_news']);

  const options = () => api('GET', path + '/content/news-options?run=' + run.id);
  const listed = await options();
  assert.equal(listed.status, 200, JSON.stringify(listed.body));
  assert.deepEqual([listed.body.runId, listed.body.query], [run.id, 'salon no-shows']);
  assert.deepEqual(listed.body.stories.map(story => [story.url, story.excludedCompetitor, story.headlineId]), [
    ['https://news.example.com/salons-deposits', null, null],
    ['https://trade.example.org/acme', 'Acme Salons', null],
    ['https://acmesalons.example.net/roundup', 'Acme Salons', null],
    ['https://city.example.com/no-shows', null, null],
  ]);
  assert.deepEqual(listed.body.stories[0], { url: 'https://news.example.com/salons-deposits',
    title: 'Salons add deposits as no-shows climb', publisher: 'Example News', publishedAt: '2026-12-07T08:00:00Z',
    excludedCompetitor: null, headlineId: null });

  const plan = body => api('POST', path + '/content/sourced-headlines', body);
  const planned = await plan({ run: run.id, url: 'https://news.example.com/salons-deposits', brief: 'Write for salon owners.' });
  assert.equal(planned.status, 201, JSON.stringify(planned.body));
  assert.deepEqual([planned.body.headline, planned.body.slug, planned.body.state, planned.body.origin, planned.body.brief],
    ['Salons add deposits as no-shows climb', 'salons-add-deposits-as-no-shows-climb', 'scheduled', 'added',
      'Write for salon owners.']);
  assert.deepEqual(planned.body.source, { kind: 'news', url: 'https://news.example.com/salons-deposits',
    title: 'Salons add deposits as no-shows climb', publisher: 'Example News', publishedAt: '2026-12-07T08:00:00Z', runId: run.id });
  assert.equal((await options()).body.stories[0].headlineId, planned.body.id);
  const read = await api('GET', path + '/content/headlines/' + planned.body.id);
  assert.deepEqual(read.body.source, planned.body.source);

  const again = await plan({ run: run.id, url: 'https://news.example.com/salons-deposits', headline: 'Deposits, a year later' });
  assert.deepEqual([again.status, again.body.message], [409, 'This story is already planned.']);
  const excluded = await plan({ run: run.id, url: 'https://trade.example.org/acme' });
  assert.deepEqual([excluded.status, excluded.body.message], [409, 'The content settings exclude "Acme Salons".']);
  const unknown = await plan({ run: run.id, url: 'https://news.example.com/elsewhere' });
  assert.deepEqual([unknown.status, unknown.body.message], [404, 'This news search did not return that story.']);
  const avoided = await plan({ run: run.id, url: 'https://city.example.com/no-shows', headline: 'A celebrity cuts no-shows' });
  assert.equal(avoided.status, 409);
  const tooLong = await plan({ run: run.id, url: 'https://city.example.com/no-shows', headline: 'x'.repeat(161) });
  assert.equal(tooLong.status, 400);

  const long = await plan({ run: run.id, url: 'https://city.example.com/no-shows' });
  assert.equal(long.status, 201, JSON.stringify(long.body));
  assert.ok(long.body.headline.length <= 160);
  assert.ok(longTitle.startsWith(long.body.headline + ' '));
  assert.equal(long.body.source.title, longTitle);

  const declined = await api('POST', path + '/content/headlines/' + long.body.id + '/decline', {});
  assert.equal(declined.status, 200, JSON.stringify(declined.body));
  const replanned = await plan({ run: run.id, url: 'https://city.example.com/no-shows', headline: 'No-shows, city by city' });
  assert.equal(replanned.status, 201, JSON.stringify(replanned.body));
});

test('news options and planning refuse another search, another tenant and a bad request', { timeout: 90_000 }, async t => {
  const { api, path } = await start(t);
  const videos = await finishedRun(api, path, { providerId: 'serpapi', capability: 'videos', input: { query: 'salon' } });
  const wrongKind = await api('GET', path + '/content/news-options?run=' + videos.id);
  assert.deepEqual([wrongKind.status, wrongKind.body.message], [400, 'This research run is not a news search.']);
  const news = await finishedRun(api, path, { providerId: 'serpapi', capability: 'news', input: { query: 'salon' } });
  const stranger = await api('GET', path + '/content/news-options?run=' + news.id, undefined, 'beta');
  assert.equal(stranger.status, 404);
  const strangerPlan = await api('POST', path + '/content/sourced-headlines',
    { run: news.id, url: 'https://news.example.com/salons-deposits' }, 'beta');
  assert.equal(strangerPlan.status, 404);
  const noRun = await api('POST', path + '/content/sourced-headlines', { url: 'https://news.example.com/salons-deposits' });
  assert.equal(noRun.status, 400);
  const extra = await api('POST', path + '/content/sourced-headlines',
    { run: news.id, url: 'https://news.example.com/salons-deposits', source: { url: 'https://planted.example' } });
  assert.equal(extra.status, 400);
});
