import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { test } from 'node:test';
import { searchAnalyticsEndpoint } from '@ever-pinler/providers';
import { createApp } from '../dist/app.js';
import { previousReportRange, reportRange, sitemapReader } from '../dist/content-link-pages.service.js';
import { ContentLinkScheduler } from '../dist/content-link-schedule.js';
import { ResearchDatabase } from '../dist/database.js';
import { contentArticleClicks } from '../dist/schema.js';

const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const body = 'Salon no-shows cost a chair a full slot.\n\n## Deposits\n\n' + filler(320);
const meta = 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.';
const site = 'https://slotwise.example.com';
const searchConsole = { domain: 'slotwise.example.com', siteUrl: 'sc-domain:slotwise.example.com', accessToken: 'access-1' };

// Stands in for the site's sitemaps and for the Search Console page report.
function standIns(t) {
  const native = globalThis.fetch;
  const stand = { sitemaps: [], reasons: [], complete: false, searchPages: [], articleClicks: {}, searchStatus: 200,
    reports: [] };
  t.mock.method(sitemapReader, 'pages', async (domain, start) => {
    assert.equal(domain, 'slotwise.example.com');
    assert.equal(start.href, site + '/');
    return { pages: stand.sitemaps, reasons: stand.reasons, read: 1, complete: stand.complete };
  });
  globalThis.fetch = async (url, init) => {
    if (String(url) !== searchAnalyticsEndpoint(searchConsole.siteUrl)) return native(url, init);
    const asked = JSON.parse(init.body);
    stand.reports.push(asked);
    if (stand.searchStatus !== 200) return new Response('{}', { status: stand.searchStatus });
    // The filtered report of the articles is answered per four-week window.
    let pages = stand.searchPages;
    if (asked.dimensionFilterGroups) pages = stand.articleClicks[asked.startDate] ?? [];
    return Response.json({ rows: pages.map(([page, clicks]) => ({ keys: [page], clicks, impressions: clicks * 10 })) });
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
  delete process.env.PINLER_GOOGLE_CONNECTIONS;
  const stand = standIns(t);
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
  await request('PATCH', path + '/site', { articleAddress: site + '/blog/{slug}' });
  const added = await request('POST', path + '/headlines', { headlines: [
    { headline: 'How to cut no-shows at a salon', keyword: 'salon no-shows' },
  ] });
  const headline = added.body.inserted[0].id;
  const created = (await request('POST', path + '/headlines/' + headline + '/article',
    { metaDescription: meta, markdown: body })).body;
  return { app, request, path, headline, article: created, stand, beta };
}

const codes = (article) => article.checks.map(check => check.code);

test('pages are added by hand on the project domain only, named, left out and kept per tenant', async t => {
  const { request, path, article, beta } = await start(t);
  assert.ok(!codes(article).includes('no-internal-links'));
  assert.deepEqual((await request('GET', path + '/link-pages')).body, []);
  for (const url of ['https://elsewhere.example/pricing', 'javascript:alert(1)', 'pricing', site + ':8443/pricing',
    'https://user:pass@slotwise.example.com/']) {
    const refused = await request('POST', path + '/link-pages', { url });
    assert.equal(refused.status, 400, url);
  }
  const added = await request('POST', path + '/link-pages', { url: site + '/guides/salon-deposits#why', title: 'Deposits' });
  assert.equal(added.status, 201, JSON.stringify(added.body));
  assert.equal(added.body.url, site + '/guides/salon-deposits');
  assert.equal(added.body.source, 'manual');
  assert.equal(added.body.projectId, undefined);
  assert.equal((await request('POST', path + '/link-pages', { url: site + '/guides/salon-deposits' })).status, 409);
  const pageId = added.body.id;
  const named = await request('PATCH', path + '/link-pages/' + pageId, { title: null, excluded: true });
  assert.equal(named.body.title, null);
  assert.equal(named.body.excluded, true);
  assert.equal((await request('PATCH', path + '/link-pages/' + crypto.randomUUID(), { excluded: true })).status, 404);
  assert.equal((await request('GET', path + '/link-pages', undefined, beta)).status, 404);
  assert.equal((await request('PATCH', path + '/link-pages/' + pageId, { excluded: false }, beta)).status, 404);
  assert.equal((await request('POST', path + '/link-pages/refresh', undefined, beta)).status, 404);
});

test('a refresh reads the sitemaps and Search Console, and keeps names and pages left out', async t => {
  const { request, path, stand } = await start(t);
  stand.sitemaps = [site + '/pricing', site + '/guides/salon-deposits'];
  stand.reasons = ['Sitemap entry limit reached.'];
  const unconnected = await request('POST', path + '/link-pages/refresh');
  assert.equal(unconnected.status, 200, JSON.stringify(unconnected.body));
  assert.deepEqual(unconnected.body.sitemaps, { found: 2, notes: ['Sitemap entry limit reached.'] });
  assert.deepEqual(unconnected.body.searchConsole, { connected: false, found: 0, articles: 0, notes: [] });
  assert.equal(unconnected.body.pages, 2);
  assert.equal(stand.reports.length, 0);
  const listed = (await request('GET', path + '/link-pages')).body;
  const deposits = listed.find(page => page.url === site + '/guides/salon-deposits');
  await request('PATCH', path + '/link-pages/' + deposits.id, { title: 'Salon deposits', excluded: true });
  const saved = await request('PATCH', '/providers/search-console/settings', { credentials: searchConsole });
  assert.equal(saved.status, 200, JSON.stringify(saved.body));
  stand.searchPages = [[site + '/pricing', 40], [site + '/guides/salon-deposits', 9], ['https://other.example.com/x', 99],
    [site + '/blog/reminder-texts', 3]];
  const refreshed = (await request('POST', path + '/link-pages/refresh')).body;
  assert.deepEqual(refreshed.searchConsole, { connected: true, found: 3, articles: 0, notes: [] });
  assert.equal(refreshed.pages, 3);
  assert.deepEqual(stand.reports[0], { ...reportRange(), dimensions: ['page'], type: 'web', rowLimit: 500 });
  const pages = (await request('GET', path + '/link-pages')).body;
  assert.deepEqual(pages.map(page => [page.url, page.source, page.clicks, page.excluded, page.title]), [
    [site + '/pricing', 'sitemap', 40, false, null],
    [site + '/blog/reminder-texts', 'search-console', 3, false, null],
    [site + '/guides/salon-deposits', 'sitemap', 9, true, 'Salon deposits'],
  ]);
  stand.searchStatus = 403;
  const refused = (await request('POST', path + '/link-pages/refresh')).body;
  assert.equal(refused.searchConsole.connected, true);
  assert.match(refused.searchConsole.notes[0], /cannot read sc-domain:slotwise\.example\.com/);
  assert.equal(refused.pages, 3);
});

test('a page that leaves the sitemaps is marked after a complete read, and comes back when listed again', async t => {
  const { request, path, article, stand } = await start(t);
  const url = (page) => site + page;
  stand.sitemaps = [url('/guides/salon-deposits'), url('/pricing'), url('/careers')];
  stand.complete = true;
  const first = (await request('POST', path + '/link-pages/refresh')).body;
  assert.deepEqual([first.added, first.missing, first.returned], [3, 0, 0]);
  await request('POST', path + '/link-pages', { url: url('/team'), title: 'Our team' });

  stand.sitemaps = [url('/pricing'), url('/careers')];
  stand.complete = false;
  const partial = (await request('POST', path + '/link-pages/refresh')).body;
  assert.deepEqual([partial.added, partial.missing, partial.returned], [0, 0, 0]);

  stand.complete = true;
  const second = (await request('POST', path + '/link-pages/refresh')).body;
  assert.deepEqual([second.added, second.missing, second.returned], [0, 1, 0]);
  const listed = (await request('GET', path + '/link-pages')).body;
  const gone = listed.filter(page => page.missingSince).map(page => page.url);
  assert.deepEqual(gone, [url('/guides/salon-deposits')]);
  const suggested = (await request('GET', path + '/articles/' + article.id + '/link-suggestions')).body;
  assert.ok(!suggested.some(page => page.url === url('/guides/salon-deposits')));
  const again = (await request('POST', path + '/link-pages/refresh')).body;
  assert.equal(again.missing, 0);

  stand.sitemaps = [url('/pricing'), url('/careers'), url('/guides/salon-deposits'), url('/guides/reminders')];
  const third = (await request('POST', path + '/link-pages/refresh')).body;
  assert.deepEqual([third.added, third.missing, third.returned], [1, 0, 1]);
  const back = (await request('GET', path + '/link-pages')).body;
  assert.deepEqual(back.filter(page => page.missingSince), []);
  const suggestedAgain = (await request('GET', path + '/articles/' + article.id + '/link-suggestions')).body;
  assert.ok(suggestedAgain.some(page => page.url === url('/guides/salon-deposits')));
});

test('each refresh is recorded, newest first, for the tenant that owns the project', async t => {
  const { request, path, stand, beta } = await start(t);
  stand.sitemaps = [site + '/pricing'];
  stand.reasons = ['Sitemap entry limit reached.'];
  await request('POST', path + '/link-pages/refresh');
  stand.sitemaps = [site + '/pricing', site + '/careers'];
  stand.reasons = [];
  await request('POST', path + '/link-pages/refresh');
  const log = (await request('GET', path + '/link-refreshes')).body;
  assert.deepEqual(log.map(entry => [entry.trigger, entry.sitemapPages, entry.searchPages, entry.added, entry.notes]), [
    ['manual', 2, 0, 1, []],
    ['manual', 1, 0, 1, ['Sitemap entry limit reached.']],
  ]);
  assert.equal(log[0].projectId, undefined);
  assert.equal((await request('GET', path + '/link-refreshes?limit=1')).body.length, 1);
  assert.equal((await request('GET', path + '/link-refreshes', undefined, beta)).status, 404);
});

test('a refresh reads the clicks of each published article in the last four weeks and the four before', async t => {
  const { app, request, path, article, stand } = await start(t);
  const articlePath = path + '/articles/' + article.id;
  await request('POST', articlePath + '/approve', { contentHash: article.contentHash });
  await request('POST', articlePath + '/publish', { contentHash: article.contentHash });
  await request('PATCH', '/providers/search-console/settings', { credentials: searchConsole });
  const address = site + '/blog/how-to-cut-no-shows-at-a-salon';
  stand.articleClicks = { [reportRange().startDate]: [[address + '/', 31], [address + '#steps', 4]],
    [previousReportRange().startDate]: [[address, 80], [site + '/blog/other', 5]] };
  const refreshed = (await request('POST', path + '/link-pages/refresh')).body;
  assert.equal(refreshed.searchConsole.articles, 1);
  const filtered = stand.reports.filter(report => report.dimensionFilterGroups);
  assert.deepEqual(filtered.map(report => [report.startDate, report.rowLimit,
    report.dimensionFilterGroups[0].filters[0].expression]), [
    [reportRange().startDate, 1000, site + '/blog/'],
    [previousReportRange().startDate, 1000, site + '/blog/'],
  ]);
  const db = app.get(ResearchDatabase).db;
  const [saved] = await db.select().from(contentArticleClicks);
  assert.deepEqual([saved.articleId, saved.url, saved.clicks, saved.impressions, saved.previousClicks,
    saved.previousImpressions], [article.id, address, 35, 350, 80, 800]);

  stand.articleClicks = { [previousReportRange().startDate]: [[address, 12]] };
  await request('POST', path + '/link-pages/refresh');
  const [quiet] = await db.select().from(contentArticleClicks);
  assert.deepEqual([quiet.clicks, quiet.previousClicks], [0, 12]);

  // A report cut at its row limit says nothing about an article it left out, so the last figures stay.
  const busy = Array.from({ length: 1000 }, (_, index) => [site + '/blog/other-' + index, 2]);
  stand.articleClicks = { [reportRange().startDate]: busy, [previousReportRange().startDate]: [[address, 40]] };
  const cut = (await request('POST', path + '/link-pages/refresh')).body;
  assert.equal(cut.searchConsole.articles, 0);
  const [unknown] = await db.select().from(contentArticleClicks);
  assert.deepEqual([unknown.clicks, unknown.previousClicks], [0, 12]);

  stand.searchStatus = 403;
  const refused = (await request('POST', path + '/link-pages/refresh')).body;
  assert.equal(refused.searchConsole.articles, 0);
  const [kept] = await db.select().from(contentArticleClicks);
  assert.deepEqual([kept.clicks, kept.previousClicks], [0, 12]);
});

test('articles to update list the pages found after each went out and the articles losing clicks', async t => {
  const { app, request, path, article, stand, beta } = await start(t);
  const updatesPath = path + '/updates';
  assert.deepEqual((await request('GET', updatesPath)).body, { newerPages: [], losingClicks: [] });
  await request('POST', path + '/link-pages', { url: site + '/guides/salon-deposits', title: 'Salon deposits' });
  const articlePath = path + '/articles/' + article.id;
  await request('POST', articlePath + '/approve', { contentHash: article.contentHash });
  await request('POST', articlePath + '/publish', { contentHash: article.contentHash });
  assert.deepEqual((await request('GET', updatesPath)).body.newerPages, []);

  await request('POST', path + '/link-pages', { url: site + '/pricing/no-show-fees', title: 'No-show fees for salons' });
  const added = await request('POST', path + '/headlines', { headlines: [
    { headline: 'Deposit rules for salons', keyword: 'salon deposit rules' },
  ] });
  const second = (await request('POST', path + '/headlines/' + added.body.inserted[0].id + '/article',
    { metaDescription: meta, markdown: body })).body;
  await request('POST', path + '/articles/' + second.id + '/approve', { contentHash: second.contentHash });
  await request('POST', path + '/articles/' + second.id + '/publish', { contentHash: second.contentHash });
  const updates = (await request('GET', updatesPath)).body;
  assert.equal(updates.newerPages.length, 1);
  const [older] = updates.newerPages;
  const address = site + '/blog/how-to-cut-no-shows-at-a-salon';
  assert.deepEqual([older.articleId, older.url], [article.id, address]);
  assert.deepEqual(older.pages.map(page => page.url).sort(), [site + '/blog/deposit-rules-for-salons',
    site + '/pricing/no-show-fees']);

  await request('PATCH', '/providers/search-console/settings', { credentials: searchConsole });
  stand.articleClicks = { [reportRange().startDate]: [[address, 13]], [previousReportRange().startDate]: [[address, 20]] };
  await request('POST', path + '/link-pages/refresh');
  const losing = (await request('GET', updatesPath)).body.losingClicks;
  assert.deepEqual(losing.map(entry => [entry.articleId, entry.url, entry.clicks, entry.previousClicks]),
    [[article.id, address, 13, 20]]);

  const db = app.get(ResearchDatabase).db;
  for (const figures of [{ clicks: 15, previousClicks: 20 }, { clicks: 0, previousClicks: 19 },
    { clicks: 0, previousClicks: 90, url: site + '/blog/an-older-slug' }]) {
    await db.update(contentArticleClicks).set({ url: address, ...figures });
    assert.deepEqual((await request('GET', updatesPath)).body.losingClicks, [], JSON.stringify(figures));
  }
  assert.equal((await request('GET', updatesPath, undefined, beta)).status, 404);
});

test('scheduled reads start right away, then wait for their period, and stop when turned off', async t => {
  const { app, request, path, stand } = await start(t);
  const scheduler = app.get(ContentLinkScheduler);
  const day = 86_400_000;
  stand.sitemaps = [site + '/pricing'];
  assert.equal((await request('PUT', path + '/settings', { linkRefreshDays: 14 })).status, 400);
  await scheduler.wake();
  assert.deepEqual((await request('GET', path + '/link-refreshes')).body, []);

  const on = (await request('PUT', path + '/settings', { linkRefreshDays: 7 })).body;
  assert.equal(on.linkRefreshDays, 7);
  assert.ok(Math.abs(new Date(on.linkRefreshDueAt).getTime() - Date.now()) < 60_000);
  await scheduler.wake();
  let log = [];
  for (let attempt = 0; attempt < 100 && !log.length; attempt++) {
    await new Promise(resolve => setTimeout(resolve, 50));
    log = (await request('GET', path + '/link-refreshes')).body;
  }
  assert.deepEqual(log.map(entry => [entry.trigger, entry.sitemapPages]), [['scheduled', 1]]);
  let settings = (await request('GET', path + '/settings')).body;
  for (let attempt = 0; attempt < 100 && new Date(settings.linkRefreshDueAt) < new Date(Date.now() + day); attempt++) {
    await new Promise(resolve => setTimeout(resolve, 50));
    settings = (await request('GET', path + '/settings')).body;
  }
  const ahead = new Date(settings.linkRefreshDueAt).getTime() - Date.now();
  assert.ok(ahead > 6.9 * day && ahead < 7.1 * day, settings.linkRefreshDueAt);
  await scheduler.wake();
  assert.equal((await request('GET', path + '/link-refreshes')).body.length, 1);

  const off = (await request('PUT', path + '/settings', { linkRefreshDays: 0 })).body;
  assert.equal(off.linkRefreshDueAt, null);
});

test('suggestions, the writer brief and the checks use the pages left in', async t => {
  const { request, path, headline, article, stand } = await start(t);
  stand.sitemaps = [site + '/guides/salon-deposits', site + '/pricing', site + '/about', site + '/guides/reminder-texts'];
  await request('POST', path + '/link-pages/refresh');
  const pages = (await request('GET', path + '/link-pages')).body;
  const reminders = pages.find(page => page.url === site + '/guides/reminder-texts');
  await request('PATCH', path + '/link-pages/' + reminders.id, { excluded: true });
  const articlePath = path + '/articles/' + article.id;
  const suggested = (await request('GET', articlePath + '/link-suggestions')).body;
  assert.deepEqual(suggested.map(page => [page.url, page.shared]), [[site + '/guides/salon-deposits', ['salon', 'deposit']]]);
  const brief = (await request('GET', path + '/headlines/' + headline + '/brief')).body;
  assert.deepEqual(brief.internalLinks, [{ url: site + '/guides/salon-deposits', title: null }]);
  assert.ok(brief.instructions.includes('Link to the pages in internalLinks where they help the reader.'));
  await request('POST', path + '/link-pages', { url: site + '/salon-no-shows-cost', title: 'What no-shows cost a salon' });
  const ranked = (await request('GET', path + '/headlines/' + headline + '/brief')).body;
  assert.deepEqual(ranked.internalLinks.map(page => page.url), [site + '/salon-no-shows-cost', site + '/guides/salon-deposits']);
  const edited = await request('PATCH', articlePath, { revision: article.revision, markdown: body + '\n\nMore text.' });
  assert.ok(codes(edited.body).includes('no-internal-links'), JSON.stringify(edited.body.checks));
  const linked = await request('PATCH', articlePath, { revision: edited.body.revision,
    markdown: body + '\n\nRead [what a deposit policy changes](/guides/salon-deposits).' });
  assert.ok(!codes(linked.body).includes('no-internal-links'));
  const rest = (await request('GET', articlePath + '/link-suggestions')).body;
  assert.deepEqual(rest.map(page => page.url), [site + '/salon-no-shows-cost']);
  assert.equal((await request('GET', path + '/articles/' + crypto.randomUUID() + '/link-suggestions')).status, 404);
});
