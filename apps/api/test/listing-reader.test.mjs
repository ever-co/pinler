import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { indexable, ListingReader, productAddresses, productLink, unqueried } from '../dist/listing-reader.js';

const site = 'https://directory.example.com';
const terms = ['Pg Bridge', 'pg-bridge.example.com'];

// The directory's pages, served for every host the reader asks for.
function directory() {
  const calls = [];
  const server = createServer((request, response) => {
    calls.push(request.method + ' ' + request.url);
    const pages = {
      '/tools/pg-bridge': [200, { 'content-type': 'text/html' }, '<h1>PG BRIDGE</h1><p>Query PostgreSQL.</p>'],
      '/tools/other': [200, { 'content-type': 'text/html' }, '<h1>Something else</h1>'],
      '/tools/longer': [200, { 'content-type': 'text/html' },
        '<p>Pg Bridges</p><a href="https://pg-bridge.example.com.au">x</a><a href="https://my-pg-bridge.example.com">y</a>'],
      '/tools/sentence': [200, { 'content-type': 'text/html' }, '<p>See https://www.pg-bridge.example.com.</p>'],
      '/tools/moved': [301, { location: '/tools/pg-bridge' }, ''],
      '/tools/away': [302, { location: 'https://elsewhere.example.org/tools/pg-bridge' }, ''],
      '/tools/loop': [302, { location: '/tools/loop' }, ''],
      '/tools/hidden': [200, { 'content-type': 'text/html', 'x-robots-tag': 'noindex' }, '<h1>Pg Bridge</h1>'],
      '/tools/malformed': [302, { location: 'http://[' }, ''],
      '/tools/gone': [410, {}, ''],
      '/tools/broken': [500, {}, ''],
    };
    const [status, headers, body] = pages[request.url] ?? [404, {}, 'Not found'];
    response.writeHead(status, headers);
    response.end(body);
  });
  return { server, calls };
}

test('a listing page is read on the destination\'s own site and only there', async t => {
  const fixture = directory();
  await new Promise(resolve => fixture.server.listen(0, '127.0.0.1', resolve));
  process.env.PINLER_LISTING_FETCH_ORIGIN = 'http://127.0.0.1:' + fixture.server.address().port;
  t.after(() => {
    fixture.server.close();
    delete process.env.PINLER_LISTING_FETCH_ORIGIN;
  });
  const reader = new ListingReader();
  const read = path => reader.page(site + path, site, terms);

  assert.deepEqual(await read('/tools/pg-bridge'), { state: 'found', mentions: true });
  assert.deepEqual(await read('/tools/other'), { state: 'found', mentions: false });
  assert.deepEqual(await read('/tools/longer'), { state: 'found', mentions: false }, 'a longer name or address is another product');
  assert.deepEqual(await read('/tools/sentence'), { state: 'found', mentions: true });
  assert.deepEqual(await read('/tools/moved'), { state: 'found', mentions: true });
  assert.deepEqual(await read('/tools/missing'), { state: 'gone', mentions: false });
  assert.deepEqual(await read('/tools/gone'), { state: 'gone', mentions: false });
  assert.deepEqual(await read('/tools/broken'), { state: 'unreadable', mentions: false });
  assert.deepEqual(await read('/tools/loop'), { state: 'unreadable', mentions: false });
  assert.deepEqual(await read('/tools/malformed'), { state: 'unreadable', mentions: false }, 'a broken redirect address is unreadable');

  const before = fixture.calls.length;
  assert.deepEqual(await read('/tools/away'), { state: 'unreadable', mentions: false });
  assert.deepEqual(fixture.calls.slice(before), ['GET /tools/away'], 'a redirect to another site is not followed');
  assert.deepEqual(await reader.page('https://elsewhere.example.org/tools/pg-bridge', site, terms),
    { state: 'unreadable', mentions: false });
  assert.deepEqual(await read('/tools/hidden'), { state: 'found', mentions: true }, 'a search page is not read for indexing');
  assert.deepEqual(await reader.page(site + '/tools/hidden', site, terms, ['pg-bridge.example.com']),
    { state: 'found', mentions: true, link: null, indexable: false });
  assert.deepEqual(await reader.page(site + '/tools/pg-bridge', site, terms, ['pg-bridge.example.com']),
    { state: 'found', mentions: true, link: null, indexable: true });
  assert.ok(fixture.calls.every(call => call.startsWith('GET ')));
});

test('a page that asks search engines to leave it out is told apart', () => {
  assert.equal(indexable('<meta name="robots" content="noindex, follow">', null), false);
  assert.equal(indexable("<meta content='NONE' name='GoogleBot'>", null), false);
  assert.equal(indexable('<meta name="robots" content="index, nofollow">', null), true);
  assert.equal(indexable('<meta name="otherbot" content="noindex">', null), true, 'another crawler is not asked');
  assert.equal(indexable('<p>noindex</p>', null), true, 'the word in the text asks nothing');
  assert.equal(indexable('', 'noarchive, noindex'), false);
  assert.equal(indexable('', 'googlebot: noindex'), false);
  assert.equal(indexable('', 'otherbot: noindex'), true);
  assert.equal(indexable('', 'unavailable_after: 25 Jun 2030 15:00:00 PST'), true);
  assert.equal(indexable('<h1>Pg Bridge</h1>', null), true);
});

test('without a stand-in, a listing page on a private address is not read', async () => {
  delete process.env.PINLER_LISTING_FETCH_ORIGIN;
  const reader = new ListingReader();
  assert.deepEqual(await reader.page('https://localhost/tools/pg-bridge', 'https://localhost', terms),
    { state: 'unreadable', mentions: false });
  assert.deepEqual(await reader.page('https://127.0.0.1/tools/pg-bridge', 'https://127.0.0.1', terms),
    { state: 'unreadable', mentions: false });
});

test('a search is matched only on the addresses its query does not carry', () => {
  const addresses = productAddresses({ websiteUrl: 'https://www.pg-bridge.example.com/docs',
    repositoryUrl: 'https://github.com/example-org/pg-bridge' });
  assert.deepEqual(addresses, ['pg-bridge.example.com', 'github.com/example-org/pg-bridge']);
  assert.deepEqual(unqueried(addresses, 'https://directory.example.com/search?q=Pg%20Bridge'), addresses);
  assert.deepEqual(unqueried(addresses, 'https://directory.example.com/search?q=https%3A%2F%2FPG-Bridge.example.com'),
    ['github.com/example-org/pg-bridge']);
  assert.deepEqual(productAddresses({ websiteUrl: null, repositoryUrl: null }), []);
});

test('a website on a host shared by many products counts with its path', () => {
  assert.deepEqual(productAddresses({ websiteUrl: 'https://github.com/example-org/pg-bridge/', repositoryUrl: null }),
    ['github.com/example-org/pg-bridge']);
  assert.deepEqual(productAddresses({ websiteUrl: 'https://www.npmjs.com/package/pg-bridge', repositoryUrl: null }),
    ['npmjs.com/package/pg-bridge']);
  assert.deepEqual(productAddresses({ websiteUrl: 'https://github.com', repositoryUrl: null }), [],
    'a bare shared host names no product');
});

test('the link to the product is found with the rel words that decide whether search engines follow it', () => {
  const addresses = ['pg-bridge.example.com', 'github.com/acme/pg-bridge'];
  const page = [
    '<a href="/tools/pg-bridge">Pg Bridge</a>',
    '<a href="https://github.com/acme/pg-bridge-extra" rel="nofollow">Another one</a>',
    '<a class="out" href="https://www.PG-Bridge.example.com/" rel="Nofollow  UGC">Website</a>',
  ].join('');
  assert.deepEqual(productLink(page, addresses), { href: 'https://www.PG-Bridge.example.com/', rel: ['nofollow', 'ugc'] });
  assert.deepEqual(productLink("<a href='https://github.com/acme/pg-bridge/tree/main'>Code</a>", addresses),
    { href: 'https://github.com/acme/pg-bridge/tree/main', rel: [] });
  assert.deepEqual(productLink('<a href=https://pg-bridge.example.com/docs rel=sponsored>Docs</a>', addresses),
    { href: 'https://pg-bridge.example.com/docs', rel: ['sponsored'] });
  assert.equal(productLink('<p>pg-bridge.example.com</p><a href="https://my-pg-bridge.example.com">x</a>', addresses), null);
});
