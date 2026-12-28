// SPDX-License-Identifier: Apache-2.0
// T1306, T1373 and T1371 for operations 5 and 6: the pages answers cited, by owner, window, order and paging, and the
// reading of one page, on made-up captured answers. The pages the old reader asks for are made up in `citedPageSites`,
// written in the form of the stand-in's exchanges so a replay can serve the same pages.
import { apiFile, unknownProject } from './api-steps.mjs';

const file = 'api-cited-pages';
const from = ['apps/api/src/buyer-questions.controller.ts', 'apps/api/src/buyer-questions.service.ts',
  'apps/api/src/research.service.ts', 'apps/api/src/listing-reader.ts'];
const oldTest = 'apps/api/test/buyer-questions-routes.test.mjs';
const day = 86_400_000;
export const listedAt = '2026-07-01T12:00:00.000Z';
const before = (milliseconds) => new Date(Date.parse(listedAt) - milliseconds).toISOString();

const review = '<html><body><h1>Best salon booking apps</h1><p>We compared <a href="https://chairbook.example.com/">Chairbook</a>'
  + ' with <a href="https://rival.example/pricing">Rival</a>.</p></body></html>';
const page = (url, answer) => ({ name: new URL(url).host + new URL(url).pathname, request: { url }, answer });
const moved = (url, location, status) => page(url, { status, headers: { location }, text: '' });
// A page reached after `count` redirects on its own site.
function hops(base, count) {
  const steps = Array.from({ length: count }, (_, index) => moved(base + (index + 1), base + (index + 2), 307));
  return [...steps, page(base + (count + 1), { headers: { 'content-type': 'text/html' }, text: '<p>Chairbook, at last.</p>' })];
}
export const citedPageSites = [
  page('https://blog.example.org/best-booking', { headers: { 'content-type': 'text/html' }, text: review }),
  page('https://news.example.net/salons', { status: 404, headers: { 'content-type': 'text/html' }, text: 'Not here.' }),
  page('https://broken.example.net/broken-list', { status: 500, headers: { 'content-type': 'text/html' }, text: 'Down.' }),
  page('http://plain.example.org/plain-list', { headers: { 'content-type': 'text/html' },
    text: '<p>Chairbook is a booking app for salons. So is bookfast.example.</p>' }),
  page('https://news.example.net/retired', { status: 410, headers: { 'content-type': 'text/html' }, text: 'Retired.' }),
  moved('https://hop.example.org/moved', '/landed', 301),
  page('https://hop.example.org/landed', { headers: { 'content-type': 'text/html' },
    text: '<p>Salon apps: <a href="https://www.bookfast.example/">Bookfast</a> and Chairbook.</p>' }),
  moved('https://away.example.org/leaves', 'https://elsewhere.example.com/offsite', 302),
  ...hops('https://steps.example.org/s', 3),
  ...hops('https://far.example.org/f', 4),
];

const best = 'Which salon booking app is best?';
const noShows = 'How do I cut salon no-shows?';
const captures = [
  { name: 'an answer a hundred days old', at: before(100 * day), input: { prompt: 'Which salon app sends reminders?',
    citations: ['https://www.bookfast.example/compare'] } },
  { name: 'an answer exactly ten days old', at: before(10 * day), input: { prompt: best, comparisonDomains: 'rival.example',
    citations: ['https://blog.example.org/best-booking#:~:text=Chairbook', 'https://rival.example/pricing',
      'https://chairbook.example.com/features'] } },
  { name: 'an answer five days old', at: before(5 * day), input: { prompt: noShows, comparisonDomains: 'rival.example',
    citations: ['https://blog.example.org/best-booking', 'https://news.example.net/salons', 'http://plain.example.org/plain-list',
      'https://broken.example.net/broken-list'] } },
  { name: 'an answer four days old citing moved pages', at: before(4 * day), input: { prompt: 'Where do salons book online?',
    citations: ['https://news.example.net/retired', 'https://hop.example.org/moved', 'https://away.example.org/leaves',
      'https://steps.example.org/s1', 'https://far.example.org/f1'] } },
  ...Array.from({ length: 11 }, (_, index) => ({ name: 'question ' + (index + 1) + ' of eleven citing one list',
    at: before(3 * day - index * 60_000), input: { prompt: 'Question ' + String(index + 1).padStart(2, '0') + ' about salon apps?',
      citations: ['https://lists.example.net/top'] } })),
  { name: 'an answer two days old with two equal pages', at: before(2 * day), input: { prompt: 'Which booking app has the best calendar?',
    citations: ['https://tie-b.example.org/b-page', 'https://tie-a.example.org/a-page', 'https://later.example.com/compare',
      'https://shop.later.example.com/deals', 'https://例え.テスト/ページ'] } },
  { name: 'an answer of the last hour', at: before(3_600_000), input: { prompt: 'Какое приложение для салона лучше?',
    citations: ['https://fresh.example.org/new'] } },
];

async function world(api) {
  await api.at('2026-01-05T09:00:00.000Z');
  const created = async (body, as = 'alpha') => (await api.ask({ name: 'a project', method: 'POST', path: '/v1/projects', body, as,
    setup: 'a project', expect: 201 })).body.id;
  const ids = { main: await created({ name: 'Chairbook', domain: 'chairbook.example.com' }) };
  await api.ask({ name: 'the competitors of the old test', method: 'PUT', path: '/v1/projects/' + ids.main + '/buyer-questions',
    body: { revision: 0, questions: [], competitors: ['rival.example', 'bookfast.example'] }, setup: 'saved competitors', expect: 200 });
  for (const capture of captures) {
    await api.at(capture.at);
    await api.ask({ name: capture.name, method: 'POST', path: '/v1/projects/' + ids.main + '/runs', setup: 'a captured answer',
      body: { providerId: 'answer-evidence', capability: 'answers', input: { engine: 'Recorded engine', answer: 'A captured answer.',
        ...capture.input } }, expect: 202 });
    await api.step('the research queue works the capture', 'the research queue worked once', () => api.bench.workQueue());
  }
  return ids;
}

async function lists(api, ids) {
  const path = '/v1/projects/' + ids.main + '/cited-pages';
  const list = (name, query, extra = {}) => api.ask({ name, path, query, ...extra });
  await api.at(listedAt);
  const listed = await list('every page of the last 90 days', undefined, { test: oldTest + ':267-276' });
  await list('pages of competitors', 'owner=competitor', { test: oldTest + ':277-279' });
  await list('pages of the project in 30 days', 'owner=project&days=30', { test: oldTest + ':280-281' });
  await list('pages of other sites', 'owner=other');
  await list('an owner nobody is', 'owner=someone', { test: oldTest + ':282' });
  await list('zero days', 'days=0', { test: oldTest + ':283' });
  await list('ten days hold the answer of exactly ten days', 'days=10');
  await list('nine days leave it out', 'days=9');
  await list('one day', 'days=1');
  await list('365 days hold the answer a hundred days old', 'days=365');
  await list('366 days', 'days=366');
  for (const [name, query] of [['days in words', 'days=abc'], ['days below zero', 'days=-1'], ['days with a leading zero', 'days=07'],
    ['a fraction of a day', 'days=1.5'], ['days given twice', 'days=1&days=30'], ['an empty owner', 'owner='],
    ['an owner in capitals', 'owner=Competitor']]) {
    await list(name, query);
  }
  await list('the first page of one', 'limit=1');
  await list('the second page of one', 'limit=1&offset=1');
  await list('an offset past the end', 'offset=1000', { empty: true });
  await list('two hundred pages', 'limit=200');
  for (const [name, query] of [['a limit of zero', 'limit=0'], ['a limit of 201', 'limit=201'], ['a limit in words', 'limit=abc'],
    ['an offset below zero', 'offset=-1'], ['a limit with a fraction', 'limit=1.5'], ['the largest offset', 'offset=2147483647'],
    ['past the largest offset', 'offset=2147483648']]) {
    await list(name, query, { empty: query === 'offset=2147483647' });
  }
  return listed.body.pages;
}

// T1371: which refusal a list gives when two apply.
async function refusalOrder(api, ids) {
  const path = (id) => '/v1/projects/' + id + '/cited-pages';
  const list = (name, id, query, extra = {}) => api.ask({ name, path: path(id), query, note: 'two refusals at once', ...extra });
  await list('a wrong owner and zero days', ids.main, 'owner=someone&days=0');
  await list('a wrong owner and a limit of zero', ids.main, 'owner=someone&limit=0');
  await list('zero days and a limit in words', ids.main, 'days=0&limit=abc');
  await list('zero days on an unknown project', unknownProject, 'days=0');
  await list('a wrong owner on another workspace', ids.main, 'owner=someone', { as: 'beta' });
  await list('a limit of zero on an unknown project', unknownProject, 'limit=0');
  await list('a project id that is no id and zero days', 'not-an-id', 'days=0');
  await api.ask({ name: 'another workspace', path: path(ids.main), as: 'beta' });
  await api.ask({ name: 'an unknown project', path: path(unknownProject) });
  await api.ask({ name: 'no key', path: path(ids.main), as: null });
}

async function checks(api, ids, pages) {
  const byUrl = (url) => pages.find((item) => item.url === url);
  const check = (name, id, pageId, extra = {}) => api.ask({ name, method: 'POST', path: '/v1/projects/' + id + '/cited-pages/'
    + pageId + '/check', ...extra });
  const top = byUrl('https://blog.example.org/best-booking');
  await check('a page that links the product and a competitor', ids.main, top.pageId, { test: oldTest + ':285-288' });
  await check('a page that is gone', ids.main, byUrl('https://news.example.net/salons').pageId, { test: oldTest + ':289-291' });
  await check('a page that cannot be read', ids.main, byUrl('https://broken.example.net/broken-list').pageId);
  await check('a page over http', ids.main, byUrl('http://plain.example.org/plain-list').pageId);
  await check('a page no stand-in answers', ids.main, byUrl('https://lists.example.net/top').pageId);
  await check('a page that was retired', ids.main, byUrl('https://news.example.net/retired').pageId);
  await check('a page moved on its own site', ids.main, byUrl('https://hop.example.org/moved').pageId);
  await check('a page moved to another site', ids.main, byUrl('https://away.example.org/leaves').pageId);
  await check('a page three redirects away', ids.main, byUrl('https://steps.example.org/s1').pageId);
  await check('a page four redirects away', ids.main, byUrl('https://far.example.org/f1').pageId);
  await api.ask({ name: 'the list shows the readings', path: '/v1/projects/' + ids.main + '/cited-pages', test: oldTest + ':292-293' });
  await api.at(new Date(Date.parse(listedAt) + 3_600_000).toISOString());
  await check('the same page read again an hour later', ids.main, top.pageId);
  await check('an id nobody cited', ids.main, 'a'.repeat(64), { test: oldTest + ':294' });
  await check('another workspace', ids.main, top.pageId, { as: 'beta', test: oldTest + ':295' });
  await check('an id of 63 characters', ids.main, top.pageId.slice(1));
  await check('an id in capitals', ids.main, top.pageId.toUpperCase());
  await check('an id that is no hash', ids.main, 'abc');
  await check('an unknown project and an id that is no hash', unknownProject, 'abc', { note: 'two refusals at once' });
  await check('a project id that is no id', 'not-an-id', top.pageId);
  await check('no key', ids.main, top.pageId, { as: null });
}

// A competitor saved after the answers: its pages count as its own from then on.
async function laterCompetitor(api, ids) {
  const path = '/v1/projects/' + ids.main;
  await api.ask({ name: 'pages of other sites before the competitor is saved', path: path + '/cited-pages', query: 'owner=other' });
  await api.ask({ name: 'a competitor saved afterwards', method: 'PUT', path: path + '/buyer-questions', expect: 200,
    body: { revision: 1, questions: [], competitors: ['rival.example', 'bookfast.example', 'later.example.com'] } });
  await api.ask({ name: 'its pages and those of its subdomains count as its own', path: path + '/cited-pages', query: 'owner=competitor' });
}

export async function citedPageRoutes(bench, book) {
  const api = apiFile(bench, book, file, from);
  api.bench = bench;
  const ids = await world(api);
  const pages = await lists(api, ids);
  await refusalOrder(api, ids);
  await checks(api, ids, pages);
  await laterCompetitor(api, ids);
}

// The demo refuses to read outside sites and to run live research, whoever asks.
export async function demoRoutes(bench, book) {
  const api = apiFile(bench, book, 'api-demo', ['apps/api/src/demo.ts', 'apps/api/src/provider-gateway.ts']);
  await api.at('2026-01-05T09:00:00.000Z');
  const id = (await api.ask({ name: 'a project', method: 'POST', path: '/v1/projects', setup: 'a project', expect: 201,
    body: { name: 'Chairbook', domain: 'chairbook.example.com' } })).body.id;
  await api.ask({ name: 'two questions', method: 'PUT', path: '/v1/projects/' + id + '/buyer-questions', setup: 'saved questions',
    expect: 200, body: { revision: 0, questions: [best, noShows], competitors: [] } });
  const check = '/v1/projects/' + id + '/cited-pages/' + 'a'.repeat(64) + '/check';
  await api.ask({ name: 'reading a cited page', method: 'POST', path: check });
  await api.ask({ name: 'reading a cited page without a key', method: 'POST', path: check, as: null });
  await api.ask({ name: 'reading a cited page of an unknown project', method: 'POST', path: '/v1/projects/' + unknownProject
    + '/cited-pages/abc/check' });
  await api.ask({ name: 'tracking on a live answer route', method: 'POST', path: '/v1/projects/' + id + '/buyer-questions/track',
    body: { providerId: 'brave-answers', intervalMinutes: 20160 } });
  await api.ask({ name: 'the questions still read', path: '/v1/projects/' + id + '/buyer-questions' });
}
