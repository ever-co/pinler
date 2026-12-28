import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  brokenLinks, canonicalCheck, crawlerUserAgent, pageOutline, PublicCheckError, publicTarget, sitemapUrls,
} from '../dist/index.js';
import { fetchPublic } from '../dist/crawler.js';

const respond = (body, contentType = 'text/html', status = 200, headers = {}) => ({
  body,
  status,
  headers: new Headers({ 'content-type': contentType, ...headers }),
});
const html = (head, body = '') => respond('<html><head>' + head + '</head><body>' + body + '</body></html>');
const moved = (location, status = 301) => respond('', 'text/html', status, { location });

function web(routes) {
  const requested = [];
  async function fetchResource(url, domain, options = {}) {
    assert.ok(url.hostname === domain || url.hostname.endsWith('.' + domain), url.href + ' outside ' + domain);
    requested.push([url.href, Boolean(options.statusOnly)]);
    const route = routes[url.href];
    if (route instanceof Error) throw route;
    return route ?? respond('', 'text/plain', 404);
  }
  return { requested, fetchResource };
}

test('reads what a person types and refuses what is not a public web address', () => {
  assert.equal(publicTarget(' example.com/guide#part ').href, 'https://example.com/guide');
  assert.equal(publicTarget('http://example.com').href, 'http://example.com/');
  assert.throws(() => publicTarget('ftp://example.com/'), PublicCheckError);
  assert.throws(() => publicTarget('https://user:secret@example.com/'), PublicCheckError);
  assert.throws(() => publicTarget('localhost'), /full host name/);
});

test('refuses private and loopback addresses before any request is sent', async () => {
  for (const address of ['http://127.0.0.1/', 'http://10.0.0.8/', 'http://[::1]/', 'http://169.254.169.254/latest/']) {
    await assert.rejects(fetchPublic(new URL(address), new URL(address).hostname), /public internet addresses/);
    await assert.rejects(pageOutline(new URL(address)), PublicCheckError);
  }
  assert.match(crawlerUserAgent, /^EverPinler\//);
});

test('extracts the heading outline in document order with its problems', async () => {
  const site = web({
    'https://example.com/robots.txt': respond('', 'text/plain', 404),
    'https://example.com/guide': html('<title> Guide </title>',
      '<h1 id="top">Guide &amp; tips</h1><h2>Setup</h2><h4>Deep</h4><h2>Use [it]</h2><h1>Second</h1><h3> </h3>'),
  });
  const result = await pageOutline(new URL('https://example.com/guide'), site.fetchResource);
  assert.equal(result.title, 'Guide');
  assert.deepEqual(result.headings.map((heading) => heading.level), [1, 2, 4, 2, 1, 3]);
  assert.equal(result.outline.text.split('\n')[2], '      Deep');
  assert.equal(result.outline.markdown.split('\n')[3], '  - Use \\[it\\]');
  assert.match(result.outline.html, /^<ul>\n<li><a href="#top">Guide &amp; tips<\/a>\n<ul>/);
  assert.equal((result.outline.html.match(/<ul>/g) ?? []).length, (result.outline.html.match(/<\/ul>/g) ?? []).length);
  const codes = result.findings.map((finding) => finding.code);
  assert.deepEqual(codes.sort(), ['empty-heading', 'several-h1', 'skipped-level', 'skipped-level'].sort());
});

test('explains a page it cannot outline', async () => {
  const site = web({
    'https://example.com/robots.txt': respond('User-agent: EverPinler\nDisallow: /private', 'text/plain'),
    'https://example.com/file.pdf': respond('%PDF', 'application/pdf'),
    'https://example.com/guarded': respond('Just a moment', 'text/html', 403, { 'cf-mitigated': 'challenge' }),
  });
  await assert.rejects(pageOutline(new URL('https://example.com/missing'), site.fetchResource), /^Error: The page returned HTTP 404\.$/);
  await assert.rejects(pageOutline(new URL('https://example.com/guarded'), site.fetchResource), /HTTP 403 and did not let Pinler read the page. If a firewall or bot protection is in front of it, allow the EverPinler user agent./);
  await assert.rejects(pageOutline(new URL('https://example.com/file.pdf'), site.fetchResource), /HTML page/);
  await assert.rejects(pageOutline(new URL('https://example.com/private/a'), site.fetchResource), /robots\.txt does not allow/);
});

test('follows a redirect to another site and reads robots.txt there', async () => {
  const site = web({
    'https://old.example/robots.txt': respond('', 'text/plain', 404),
    'https://old.example/': moved('https://new.example/home'),
    'https://new.example/robots.txt': respond('', 'text/plain', 404),
    'https://new.example/home': html('<title>Home</title>', '<h1>Home</h1>'),
  });
  const result = await pageOutline(new URL('https://old.example/'), site.fetchResource);
  assert.equal(result.finalUrl, 'https://new.example/home');
  assert.ok(site.requested.some(([url]) => url === 'https://new.example/robots.txt'));
});

test('lists page addresses from a sitemap index and leaves image entries out', async () => {
  const ns = 'http://www.sitemaps.org/schemas/sitemap/0.9';
  const site = web({
    'https://example.com/robots.txt': respond('Sitemap: https://example.com/index.xml', 'text/plain'),
    'https://example.com/index.xml': respond('<sitemapindex xmlns="' + ns + '"><sitemap><loc>https://example.com/pages.xml</loc></sitemap></sitemapindex>', 'application/xml'),
    'https://example.com/pages.xml': respond('<urlset xmlns="' + ns + '" xmlns:image="http://www.google.com/schemas/sitemap-image/1.1">' +
      '<url><loc>https://example.com/a</loc><image:image><image:loc>https://example.com/a.png</image:loc></image:image></url>' +
      '<url><loc>https://example.com/b</loc></url><url><loc>https://elsewhere.example/c</loc></url></urlset>', 'application/xml'),
  });
  const result = await sitemapUrls(new URL('https://example.com/'), site.fetchResource);
  assert.equal(result.source, 'robots.txt');
  assert.deepEqual(result.urls, ['https://example.com/a', 'https://example.com/b']);
  assert.equal(result.skippedLocations, 1);
  assert.equal(result.sitemaps.length, 2);
  const direct = await sitemapUrls(new URL('https://example.com/pages.xml'), site.fetchResource);
  assert.equal(direct.source, 'configured');
  await assert.rejects(sitemapUrls(new URL('https://example.com/none.xml'), site.fetchResource), /No sitemap could be read: Sitemap returned HTTP 404/);
});

test('finds conflicting, misplaced and relative canonicals', async () => {
  const site = web({
    'https://example.com/robots.txt': respond('', 'text/plain', 404),
    'https://example.com/a': html('<link rel="canonical" href="/a"><link rel="canonical" href="https://example.com/b">', '<link rel="canonical" href="/c">'),
  });
  const result = await canonicalCheck(new URL('https://example.com/a'), site.fetchResource);
  const codes = result.findings.map((finding) => finding.code);
  assert.ok(codes.includes('conflicting'));
  assert.ok(codes.includes('in-body'));
  assert.ok(codes.includes('relative'));
  assert.equal(result.chain.length, 0);
});

test('follows a canonical chain across sites and reports a loop', async () => {
  const site = web({
    'https://example.com/robots.txt': respond('', 'text/plain', 404),
    'https://other.example/robots.txt': respond('', 'text/plain', 404),
    'https://example.com/a': html('<link rel="canonical" href="https://other.example/b">'),
    'https://other.example/b': html('<link rel="canonical" href="https://example.com/c">'),
    'https://example.com/c': html('<link rel="canonical" href="https://example.com/a">'),
  });
  const result = await canonicalCheck(new URL('https://example.com/a'), site.fetchResource);
  const codes = result.findings.map((finding) => finding.code);
  assert.ok(codes.includes('cross-domain'));
  assert.ok(codes.includes('loop'));
  assert.deepEqual(result.chain.map((hop) => hop.url), ['https://other.example/b', 'https://example.com/c']);
});

test('reports a self canonical as fine and a missing or noindex target as errors', async () => {
  const site = web({
    'https://example.com/robots.txt': respond('', 'text/plain', 404),
    'https://example.com/self': html('<link rel="canonical" href="https://example.com/self">'),
    'https://example.com/gone': html('<link rel="canonical" href="https://example.com/missing">'),
    'https://example.com/hidden': html('<link rel="canonical" href="https://example.com/noindex">'),
    'https://example.com/noindex': html('<meta name="robots" content="noindex">'),
    'https://example.com/header': respond('<html></html>', 'text/html', 200, { link: '<https://example.com/header>; rel="canonical"' }),
    'https://example.com/none': html('<title>No canonical</title>'),
  });
  const codes = async (path) => (await canonicalCheck(new URL('https://example.com' + path), site.fetchResource)).findings.map((finding) => finding.code);
  assert.deepEqual(await codes('/self'), ['self']);
  assert.deepEqual(await codes('/header'), ['self']);
  assert.ok((await codes('/gone')).includes('target-status'));
  assert.ok((await codes('/hidden')).includes('target-noindex'));
  assert.deepEqual(await codes('/none'), ['missing']);
});

test('checks every link on a page once, without downloading link bodies', async () => {
  const site = web({
    'https://example.com/robots.txt': respond('', 'text/plain', 404),
    'https://example.com/': html('<title>Home</title>',
      '<a href="/ok">OK</a><a href="/ok#again">Again</a><a href="/gone">Gone</a><a href="/old">Old</a>' +
      '<a href="https://partner.example/x">Partner</a><a href="https://shy.example/">Shy</a><a href="https://down.example/">Down</a>' +
      '<a href="mailto:a@example.com">Mail</a><a href="#top">Top</a><a href="/">Home</a>'),
    'https://example.com/ok': respond(''),
    'https://example.com/old': moved('/ok', 308),
    'https://partner.example/x': respond(''),
    'https://shy.example/': respond('', 'text/html', 403),
    'https://down.example/': Object.assign(new Error('getaddrinfo ENOTFOUND down.example'), { code: 'ENOTFOUND' }),
  });
  const result = await brokenLinks(new URL('https://example.com/'), { scope: 'page' }, site.fetchResource);
  const outcome = Object.fromEntries(result.links.map((link) => [link.url, link.outcome]));
  assert.deepEqual(outcome, {
    'https://example.com/ok': 'ok',
    'https://example.com/gone': 'broken',
    'https://example.com/old': 'redirected',
    'https://partner.example/x': 'ok',
    'https://shy.example/': 'blocked',
    'https://down.example/': 'error',
    'https://example.com/': 'ok',
  });
  assert.equal(result.links.find((link) => link.outcome === 'error').reason, 'The host name does not resolve. Check the address.');
  assert.equal(result.summary.skipped, 2);
  assert.equal(result.summary.broken, 1);
  const linkRequests = site.requested.filter(([url]) => !url.endsWith('/robots.txt') && url !== 'https://example.com/');
  assert.ok(linkRequests.every(([, statusOnly]) => statusOnly));
  assert.equal(site.requested.filter(([url]) => url === 'https://example.com/ok').length, 2);
});

test('crawls a few pages of a site and names the pages each broken link is on', async () => {
  const site = web({
    'https://example.com/robots.txt': respond('User-agent: *\nDisallow: /admin', 'text/plain'),
    'https://example.com/': html('', '<a href="/a">A</a><a href="/b">B</a><a href="/admin/x">Admin</a><a href="/report.pdf">PDF</a>'),
    'https://example.com/a': html('', '<a href="/missing">Missing</a><a href="/b">B</a>'),
    'https://example.com/b': html('', '<a href="/missing">Missing again</a><a href="/c">C</a>'),
    'https://example.com/c': html('', '<a href="/deeper">Deeper</a>'),
    'https://example.com/report.pdf': respond('%PDF', 'application/pdf'),
  });
  const result = await brokenLinks(new URL('https://example.com/'), { scope: 'site', maxPages: 3 }, site.fetchResource);
  assert.deepEqual(result.pages.map((page) => page.url), ['https://example.com/', 'https://example.com/a', 'https://example.com/b']);
  const missing = result.links.find((link) => link.url === 'https://example.com/missing');
  assert.equal(missing.outcome, 'broken');
  assert.deepEqual(missing.foundOn, ['https://example.com/a', 'https://example.com/b']);
  assert.equal(result.limits.pagesLimited, true);
  assert.equal(result.links.find((link) => link.url === 'https://example.com/report.pdf').outcome, 'ok');
  assert.ok(!site.requested.some(([url]) => url === 'https://example.com/deeper'));
  await assert.rejects(brokenLinks(new URL('https://example.com/'), { scope: 'site', maxPages: 11 }, site.fetchResource), /from 1 to 10 pages/);
});

test('a site crawl does not read a page on another site that one of its pages redirects to', async () => {
  const requested = [];
  const routes = {
    'https://example.com/robots.txt': respond('', 'text/plain', 404),
    'https://example.com/': html('', '<a href="/login">Sign in</a><a href="/about">About</a>'),
    'https://example.com/login': moved('https://id.other.example/login', 302),
    'https://example.com/about': html('', '<a href="/">Home</a>'),
    'https://id.other.example/robots.txt': respond('', 'text/plain', 404),
    'https://id.other.example/login': html('', '<a href="https://id.other.example/help">Help</a>'),
  };
  async function fetchResource(url, domain, options = {}) {
    requested.push([url.href, Boolean(options.statusOnly)]);
    return routes[url.href] ?? respond('', 'text/plain', 404);
  }
  const result = await brokenLinks(new URL('https://example.com/'), { scope: 'site', maxPages: 5 }, fetchResource);
  const login = result.pages.find((page) => page.url === 'https://example.com/login');
  assert.match(login.reason, /another site, id\.other\.example/);
  assert.deepEqual(result.links.map((link) => link.url).sort(), ['https://example.com/', 'https://example.com/about', 'https://example.com/login']);
  const loginLink = result.links.find((link) => link.url === 'https://example.com/login');
  assert.equal(loginLink.outcome, 'redirected');
  assert.equal(loginLink.finalUrl, 'https://id.other.example/login');
  const foreignReads = requested.filter(([url, statusOnly]) => url.startsWith('https://id.other.example/') && !statusOnly);
  assert.deepEqual(foreignReads, []);
});

test('sends at most 50 requests to one other site in a check, redirects included', async () => {
  const links = Array.from({ length: 60 }, (_, index) => '<a href="https://victim.example/p' + index + '">P' + index + '</a>').join('');
  const routes = {
    'https://example.com/robots.txt': respond('', 'text/plain', 404),
    'https://example.com/': html('', '<a href="https://hop.example/go">Go</a>' + links),
    'https://hop.example/go': moved('https://victim.example/landing', 302),
  };
  const requested = [];
  async function fetchResource(url, domain, options = {}) {
    requested.push(url.href);
    return routes[url.href] ?? respond('');
  }
  const result = await brokenLinks(new URL('https://example.com/'), { scope: 'page' }, fetchResource);
  assert.equal(requested.filter((url) => url.startsWith('https://victim.example/')).length, 50);
  const skipped = result.links.filter((link) => link.outcome === 'not checked');
  assert.equal(skipped.length, 11);
  assert.ok(skipped.every((link) => /the most it sends to one other site/.test(link.reason)));
  assert.equal(result.summary.notChecked, 11);
  assert.deepEqual(result.notes, ['One check sends at most 50 requests to the same other site, so some links to it were not checked.']);
});

test('free check lookups run two at a time and stop waiting for a name server that never answers', async () => {
  const { LookupGate } = await import('../dist/lookup-gate.js');
  const started = [];
  const silent = new LookupGate(2, 50, (host) => {
    started.push(host);
    return new Promise(() => {});
  });
  const waited = await Promise.allSettled(['a.example', 'b.example', 'c.example'].map((host) => silent.lookup(host)));
  assert.deepEqual(started, ['a.example', 'b.example']);
  assert.ok(waited.every((outcome) => outcome.status === 'rejected' && outcome.reason.code === 'EAI_AGAIN'));
  await assert.rejects(fetchPublic(new URL('https://never.example/'), 'never.example', { lookup: silent.lookup }), { code: 'EAI_AGAIN' });
  assert.equal(started.length, 2);

  const answering = new LookupGate(1, 1000, async (host) => [{ address: '93.184.215.14', family: 4, host }]);
  const answers = await Promise.all(['d.example', 'e.example'].map((host) => answering.lookup(host)));
  assert.deepEqual(answers.map((records) => records[0].host), ['d.example', 'e.example']);
});
