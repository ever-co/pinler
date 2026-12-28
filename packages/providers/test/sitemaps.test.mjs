import assert from 'node:assert/strict';
import { test } from 'node:test';
import { pageAudit } from '../dist/audit.js';
import { listProviders } from '../dist/index.js';

const ctx = { domain: 'example.org', market: 'US', language: 'en' };
const home = 'https://example.org/';
const ns = 'http://www.sitemaps.org/schemas/sitemap/0.9';
const document = (body, contentType = 'application/xml', status = 200, headers = {}) => ({
  body,
  status,
  headers: new Headers({ 'content-type': contentType, ...headers }),
});
const page = (links = '') =>
  document('<html><title>Guide</title><h1>Guide</h1>' + links + '</html>', 'text/html');
const urlset = (...locs) =>
  '<urlset xmlns="' +
  ns +
  '">' +
  locs.map((loc) => '<url><loc>' + loc + '</loc></url>').join('') +
  '</urlset>';
const index = (...locs) =>
  '<sitemapindex xmlns="' +
  ns +
  '">' +
  locs.map((loc) => '<sitemap><loc>' + loc + '</loc></sitemap>').join('') +
  '</sitemapindex>';
function site(routes) {
  const requested = [];
  async function fetchResource(url, domain, options = {}) {
    assert.equal(domain, 'example.org');
    requested.push(url.href);
    const response = routes[url.href] ?? document('', 'text/plain', 404);
    if (options.byteLimit && Buffer.byteLength(response.body) > options.byteLimit)
      throw new Error('Sitemap exceeds the XML byte limit.');
    return response;
  }
  return { requested, run: (input = {}) => pageAudit.run('audit', input, ctx, fetchResource) };
}
const observation = (r, kind) => r.observations.find((o) => o.kind === kind);

test('default audits follow HTML links and snapshots remain offline', async () => {
  const s = site({
    [home]: page('<a href="/linked">Next</a>'),
    [home + 'linked']: page(),
    [home + 'robots.txt']: document('Sitemap: ' + home + 'site.xml', 'text/plain'),
  });
  const fields = listProviders().find((p) => p.id === 'page-audit').operations.audit.fields;
  assert.deepEqual(fields.find((f) => f.name === 'discovery').options, ['links', 'sitemaps']);
  assert.ok(fields.some((f) => f.name === 'sitemapUrl'));
  const r = await s.run({ maxPages: 2 });
  assert.deepEqual(s.requested, [home + 'robots.txt', home, home + 'linked']);
  assert.equal(observation(r, 'sitemap-coverage'), undefined);
  s.requested.length = 0;
  await s.run({ html: '<html><title>Saved</title></html>' });
  await assert.rejects(s.run({ html: '<html/>', discovery: 'sitemaps' }), /live URL audit/);
  await assert.rejects(s.run({ sitemapUrl: 'https://another.example/feed.xml' }), /project domain/);
  assert.deepEqual(s.requested, []);
});

test('robots-declared index follows scoped XML locations and records actual HTML inspection', async () => {
  const s = site({
    [home + 'robots.txt']: document(
      'User-agent: *\nDisallow: /closed\nSitemap: ' + home + 'index.xml',
      'text/plain',
    ),
    [home + 'index.xml']: document(
      index(home + 'pages.xml', home + 'index.xml', home + 'closed-map.xml'),
    ),
    [home + 'pages.xml']: document(
      '<s:urlset xmlns:s="' +
        ns +
        '" xmlns:image="urn:images"><s:url><image:loc>' +
        home +
        'picture</image:loc><s:loc>' +
        home +
        'guide?a=1&amp;b=2</s:loc></s:url><s:url><s:loc>' +
        home +
        'guide?a=1&amp;b=2#intro</s:loc></s:url><s:url><s:loc>' +
        home +
        'closed-page</s:loc></s:url><s:url><s:loc>https://outside.example/guide</s:loc></s:url></s:urlset>',
    ),
    [home]: page('<a href="/linked">Another page</a>'),
    [home + 'guide?a=1&b=2']: document('', 'text/html', 302, { location: '/guide-current' }),
    [home + 'guide-current']: page(),
    [home + 'linked']: page(),
  });
  const r = await s.run({ discovery: 'sitemaps', maxPages: 4 });
  const m = observation(r, 'sitemap-coverage'),
    pages = observation(r, 'audit-coverage');
  assert.equal(m.value, 'partial');
  assert.equal(m.details.source, 'robots.txt');
  assert.equal(m.details.documentsRead, 2);
  assert.equal(m.details.skippedLocations, 1);
  assert.equal(m.details.discoveredPages.length, 2);
  assert.deepEqual(pages.details.inspectedUrls, [home, home + 'guide-current', home + 'linked']);
  assert.deepEqual(
    pages.details.attempts.map((a) => a.source),
    ['start', 'sitemap', 'sitemap', 'link'],
  );
  assert.equal(pages.details.attempts[1].from, home + 'pages.xml');
  assert.equal(pages.details.attempts[2].outcome, 'unavailable');
  assert.match(r.observations.find((o) => o.url === home + 'closed-map.xml').details.reason, /robots/);
  assert.ok(
    !s.requested.some(
      (u) => u.includes('closed') || u.includes('outside.example') || u.includes('picture'),
    ),
  );
  assert.equal(s.requested.filter((u) => u === home + 'robots.txt').length, 1);
  assert.ok(r.recommendations.every((a) => a.evidence.every((i) => r.observations[i])));
});

test('conventional empty sitemap, invalid documents and missing sitemaps have distinct coverage', async () => {
  const empty = site({ [home]: page(), [home + 'sitemap.xml']: document(urlset()) });
  const e = observation(await empty.run({ discovery: 'sitemaps' }), 'sitemap-coverage');
  assert.equal(e.value, 'complete');
  assert.equal(e.details.source, 'conventional');
  assert.deepEqual(e.details.discoveredPages, []);
  for (const [response, expected] of [
    [document('', 'text/plain', 404), /HTTP 404/],
    [document('<urlset><url>'), /well-formed/],
    [document('<!DOCTYPE urlset><urlset/>'), /document type/],
    [document('<urlset xmlns="urn:elsewhere"/>'), /well-formed/],
    [document(' '.repeat(512001)), /byte limit/],
  ]) {
    const s = site({
      [home]: page(),
      [home + 'custom.xml']: response,
      [home + 'robots.txt']: document('Sitemap: ' + home + 'other.xml', 'text/plain'),
    });
    const r = await s.run({ sitemapUrl: home + 'custom.xml' });
    assert.equal(observation(r, 'sitemap-coverage').value, 'unavailable');
    assert.equal(observation(r, 'sitemap-coverage').details.source, 'configured');
    assert.match(observation(r, 'sitemap-document').details.reason, expected);
    assert.deepEqual(observation(r, 'audit-coverage').details.inspectedUrls, [home]);
    assert.ok(!s.requested.includes(home + 'other.xml'));
  }
});

test('large audits read a bounded multi-megabyte sitemap and preserve its actual entry coverage', async () => {
  const rows = Array.from({ length: 24_000 }, (_, i) =>
    '<url><loc>' + home + 'articles/organic-search-index-' + i + '</loc><lastmod>2026-01-01</lastmod></url>'
  ).join('');
  const xml = '<urlset xmlns="' + ns + '">' + rows + '</urlset>';
  assert.ok(Buffer.byteLength(xml) > 2_000_000);
  const run = (maxPages, body) => site({
    [home]: page(),
    [home + 'sitemap.xml']: document(body),
    [home + 'articles/organic-search-index-0']: page(),
  }).run({ discovery: 'sitemaps', maxPages });
  const small = await run(20, xml);
  assert.equal(observation(small, 'sitemap-coverage').details.limits.responseBytes, 512_000);
  assert.match(observation(small, 'sitemap-document').details.reason, /byte limit/);
  const large = await run(21, xml);
  const coverage = observation(large, 'sitemap-coverage');
  assert.equal(coverage.value, 'partial');
  assert.equal(coverage.details.limits.responseBytes, 4_000_000);
  assert.equal(coverage.details.entriesConsidered, 100);
  assert.equal(observation(large, 'sitemap-document').details.entriesFound, 24_000);
  assert.ok(observation(large, 'audit-coverage').details.inspectedUrls.includes(home + 'articles/organic-search-index-0'));
  const over = await run(50, ' '.repeat(4_000_001));
  assert.match(observation(over, 'sitemap-document').details.reason, /byte limit/);
});

test('sitemap index depth, document, entry and page budgets bound separate discovery work', async () => {
  const route = (i) => home + 'm' + i + '.xml';
  const depth = site({
    [home]: page(),
    [route(0)]: document(index(route(1))),
    [route(1)]: document(index(route(2))),
    [route(2)]: document(index(route(3))),
    [route(3)]: document(urlset(home + 'x')),
  });
  const d = observation(await depth.run({ sitemapUrl: route(0) }), 'sitemap-coverage');
  assert.equal(d.details.documentsRead, 3);
  assert.match(d.details.reasons.join(' '), /depth limit/);
  assert.ok(!depth.requested.includes(route(3)));
  const children = Array.from({ length: 10 }, (_, i) => route(i + 1));
  const many = site({
    [home]: page(),
    [route(0)]: document(index(...children)),
    ...Object.fromEntries(children.map((u) => [u, document(urlset())])),
  });
  const maps = observation(await many.run({ sitemapUrl: route(0) }), 'sitemap-coverage');
  assert.equal(maps.details.documentsRead, 8);
  assert.match(maps.details.reasons.join(' '), /document limit/);
  const pageUrls = Array.from({ length: 120 }, (_, i) => home + 'p' + i);
  const capped = site({
    [home]: page(),
    [route(0)]: document(urlset(...pageUrls)),
    [pageUrls[0]]: page(),
  });
  const r = await capped.run({ sitemapUrl: route(0), maxPages: 2 });
  assert.equal(observation(r, 'sitemap-coverage').details.entriesConsidered, 100);
  assert.equal(observation(r, 'sitemap-document').details.entriesFound, 120);
  assert.equal(observation(r, 'sitemap-coverage').value, 'partial');
  assert.equal(observation(r, 'audit-coverage').details.remaining, 99);
  assert.deepEqual(observation(r, 'audit-coverage').details.inspectedUrls, [home, pageUrls[0]]);
});

test('redirect aliases are inspected once and a blocked start does not discard allowed evidence', async () => {
  const s = site({
    [home + 'robots.txt']: document('User-agent: *\nDisallow: /start', 'text/plain'),
    [home + 'map.xml']: document(urlset(home + 'alias', home + 'final', home + 'pdf')),
    [home + 'alias']: document('', 'text/html', 301, { location: '/final' }),
    [home + 'final']: page(),
    [home + 'pdf']: document('sample', 'application/pdf'),
  });
  const r = await s.run({ url: home + 'start', sitemapUrl: home + 'map.xml', maxPages: 4 });
  assert.deepEqual(observation(r, 'audit-coverage').details.inspectedUrls, [home + 'final']);
  assert.deepEqual(
    observation(r, 'audit-coverage').details.attempts.map((a) => a.outcome),
    ['unavailable', 'inspected', 'non-HTML'],
  );
  assert.equal(s.requested.filter((u) => u === home + 'final').length, 1);
  assert.ok(!s.requested.includes(home + 'start'));
});

test('failed robots permissions and disallowed sitemap redirect targets stay unavailable', async () => {
  const unavailable = site({ [home + 'robots.txt']: document('', 'text/plain', 503), [home]: page() });
  const r = await unavailable.run({ discovery: 'sitemaps' });
  assert.equal(observation(r, 'sitemap-coverage').value, 'unavailable');
  assert.deepEqual(observation(r, 'audit-coverage').details.inspectedUrls, []);
  assert.ok(unavailable.requested.every((url) => url === home + 'robots.txt'));
  const denied = site({
    [home]: page(),
    [home + 'robots.txt']: document('User-agent: *\nDisallow: /restricted', 'text/plain'),
    [home + 'map.xml']: document('', 'text/plain', 302, { location: '/restricted/map.xml' }),
  });
  const blocked = await denied.run({ sitemapUrl: home + 'map.xml' });
  assert.equal(observation(blocked, 'sitemap-coverage').value, 'unavailable');
  assert.match(observation(blocked, 'sitemap-document').details.reason, /robots/);
  assert.ok(!denied.requested.includes(home + 'restricted/map.xml'));
});

test('the link hub lists sitemap pages on the project domain and keeps robots.txt rules', async () => {
  const { sitemapPages } = await import('../dist/index.js');
  const requested = [];
  const routes = {
    [home + 'robots.txt']: document('User-agent: *\nDisallow: /private/\nSitemap: ' + home + 'pages.xml', 'text/plain'),
    [home + 'pages.xml']: document(urlset(home + 'pricing', home + 'guides/no-shows#top', 'https://elsewhere.example/x',
      home + 'pricing')),
  };
  async function fetchResource(url, domain) {
    assert.equal(domain, 'example.org');
    requested.push(url.href);
    return routes[url.href] ?? document('', 'text/plain', 404);
  }
  const found = await sitemapPages('example.org', new URL(home), { fetchResource });
  assert.deepEqual(found.pages, [home + 'pricing', home + 'guides/no-shows']);
  assert.equal(found.read, 1);
  assert.ok(found.reasons.some(reason => /outside the project scope/.test(reason)));
  assert.equal(found.complete, true);
  assert.deepEqual(requested, [home + 'robots.txt', home + 'pages.xml']);
  routes[home + 'robots.txt'] = document('User-agent: *\nSitemap: ' + home + 'pages.xml\nSitemap: ' + home + 'gone.xml',
    'text/plain');
  const partial = await sitemapPages('example.org', new URL(home), { fetchResource });
  assert.deepEqual(partial.pages, [home + 'pricing', home + 'guides/no-shows']);
  assert.equal(partial.complete, false);
  routes[home + 'robots.txt'] = document('User-agent: *\nDisallow: /', 'text/plain');
  const blocked = await sitemapPages('example.org', new URL(home), { fetchResource });
  assert.deepEqual(blocked.pages, []);
  assert.ok(blocked.reasons.length > 0);
  assert.equal(blocked.complete, false);
  await assert.rejects(sitemapPages('example.org', new URL('https://elsewhere.example/')), /project domain/);
});
