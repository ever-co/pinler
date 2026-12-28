// SPDX-License-Identifier: Apache-2.0
// The page checks of the old code (`packages/providers/src/public-checks.ts`) on a made-up web: the outline, the
// sitemap addresses, the canonical, the robots file of a site and the broken links, as the free tools call them.
//
// The old checks take the reader of pages as a parameter, so they read `page-web.json` here and never the network.
// The reader does what the old one does (`packages/providers/src/crawler.ts:36-63`, `outbound.ts:29-47`) with the old
// functions themselves where they decide: `checkScope` for the address, `pinnedAgent` for the addresses a name has,
// `LookupGate` for a name server that never answers. Only the transfer is made up: what a site answers, how long it
// takes, and how a connection fails.
import { Buffer } from 'node:buffer';
import { readFile } from 'node:fs/promises';
import { made, namedCases } from './common.mjs';

export const checksFile = 'packages/providers/src/public-checks.ts';
export const readerFiles = ['packages/providers/src/crawler.ts', 'packages/providers/src/outbound.ts', 'packages/providers/src/lookup-gate.ts',
  'packages/providers/src/sitemaps.ts', 'packages/providers/src/audit-budget.ts', 'packages/providers/src/contracts.ts'];
export const built = (file) => file.replace('/src/', '/dist/').replace(/\.ts$/, '.js');

// The address every name has unless `names` says otherwise, as the stand-in of the programme gives it. Nothing ever
// connects to it.
const publicAddress = '93.184.215.14';
const notFound = { status: 404, headers: { 'content-type': 'text/plain' }, body: '' };
const sitemapSpace = 'http://www.sitemaps.org/schemas/sitemap/0.9';
// The old reader gives up on an answer after 12 seconds (`crawler.ts:43`) and on a name after 10 (`public-checks.ts:27`).
export const answerTimeoutMs = 12_000;
export const lookupWaitMs = 10_000;
// The old reader receives a body in pieces; these are their size here.
export const chunkBytes = 16_384;

export const networkFailures = {
  'connection refused': 'ECONNREFUSED',
  'connection reset': 'ECONNRESET',
  'connect timeout': 'UND_ERR_CONNECT_TIMEOUT',
  'headers timeout': 'UND_ERR_HEADERS_TIMEOUT',
  'certificate expired': 'CERT_HAS_EXPIRED',
  'certificate for another name': 'ERR_TLS_CERT_ALTNAME_INVALID',
  'certificate not verified': 'UNABLE_TO_VERIFY_LEAF_SIGNATURE',
  'self-signed certificate': 'DEPTH_ZERO_SELF_SIGNED_CERT',
  'self-signed certificate in the chain': 'SELF_SIGNED_CERT_IN_CHAIN',
  'socket closed': 'UND_ERR_SOCKET',
};
export const nameFailures = { 'not found': 'ENOTFOUND', 'name server failure': 'EAI_FAIL' };

const answer = (status, headers, body) => ({ status, headers, body });
const html = (head, body = '', headers = {}) => answer(200, { 'content-type': 'text/html; charset=utf-8', ...headers },
  '<!doctype html><html><head>' + head + '</head><body>' + body + '</body></html>');
const plain = (body, status = 200, type = 'text/plain') => answer(status, { 'content-type': type }, body);
const moved = (location, status = 301) => {
  const headers = { 'content-type': 'text/html' };
  if (location !== null) headers.location = location;
  return answer(status, headers, '');
};
const failing = (kind) => ({ failure: kind });
const slow = (route, delayMs) => ({ ...route, delayMs });
const xml = (body, status = 200) => answer(status, { 'content-type': 'application/xml' }, body);
const urlset = (locations) => xml('<urlset xmlns="' + sitemapSpace + '">'
  + locations.map((location) => '<url><loc>' + location + '</loc></url>').join('') + '</urlset>');
const sitemapIndex = (locations) => xml('<sitemapindex xmlns="' + sitemapSpace + '">'
  + locations.map((location) => '<sitemap><loc>' + location + '</loc></sitemap>').join('') + '</sitemapindex>');
const headings = (list) => list.map(([level, text, id]) => '<h' + level + (id === undefined ? '' : ' id="' + id + '"') + '>' + text
  + '</h' + level + '>').join('');
const links = (list) => list.map(([href, text]) => '<a href="' + href + '">' + text + '</a>').join('');
const noRobots = (...hosts) => hosts.map((host) => ['https://' + host + '/robots.txt', notFound]);
const many = (count, make) => Array.from({ length: count }, (_, index) => make(index));
// A chain of `count` redirects on one site that ends on a page: `start`, `start-1`, ... `start-count`.
const redirectChain = (origin, start, count, end) => many(count + 1, (index) => {
  const path = index === 0 ? start : start + '-' + index;
  if (index === count) return [origin + path, end];
  return [origin + path, moved(start + '-' + (index + 1))];
});
// A body of exactly `bytes` bytes: `before`, a comment made of `sign`, `after`.
const sized = (bytes, before, sign, after) => {
  const fixed = Buffer.byteLength(before + '<!--' + '-->' + after);
  const signBytes = Buffer.byteLength(sign);
  const times = Math.floor((bytes - fixed) / signBytes);
  const rest = bytes - fixed - times * signBytes;
  return { pieces: [before, '<!--', [sign, times], ['x', rest], '-->', after] };
};
const codesOf = (output) => output?.findings?.map((finding) => finding.code) ?? [];
const has = (output, code) => codesOf(output).includes(code);
const sameList = (left, right) => JSON.stringify(left) === JSON.stringify(right);
const fails = (text) => (_output, error) => error !== undefined && error.includes(text);

function outlineSite() {
  const origin = 'https://outline.example';
  const at = (path) => origin + path;
  // 79 signs and an emoji: the old code cuts the heading at 80 UTF-16 units, in the middle of the emoji.
  const cutEmoji = 'x'.repeat(79) + '😀 and more words after the cut';
  const routes = [
    ...noRobots('outline.example', 'www.outline.example', 'two.example', 's1.example', 's2.example', 's3.example', 's4.example', 's5.example'),
    [at('/good'), html('<title> Booking guide </title>', headings([[1, 'Booking guide', 'top'], [2, 'Before'], [3, 'Pay'], [2, 'After']]))],
    [at('/none'), html('<title>Nothing</title>', '<p>No headings at all.</p>')],
    [at('/many'), html('', headings([[1, 'One'], [1, 'Two'], [1, 'Three'], [2, 'Sub']]))],
    [at('/empty-one'), html('', headings([[1, 'Title'], [2, ' '], [2, 'Kept']]))],
    [at('/empty-two'), html('', headings([[1, ''], [2, '  '], [3, 'x']]))],
    [at('/skips'), html('', headings([[1, 'Top'], [3, 'Booking a chair at the salon on a busy Saturday morning, with a colour treatment and a cut'],
      [2, 'Back'], [5, cutEmoji], ...many(12, (index) => [[1, 'Part ' + index], [3, 'Detail ' + index]]).flat()]))],
    [at('/limited'), html('', headings(many(501, (index) => [index === 0 ? 1 : 2, 'Heading ' + index])))],
    [at('/exactly-500'), html('', headings(many(500, (index) => [index === 0 ? 1 : 2, 'Heading ' + index])))],
    [at('/escapes'), html('', headings([[1, 'Fish &amp; chips &lt;b&gt;bold&lt;/b&gt; "quoted"', ' a&amp;b"&lt;x&gt; '],
      [2, 'Use [it] *now* _here_ `code` \\ back', ''], [2, 'Plain', '   '], [4, 'Jump down'], [2, 'Up again'], [6, 'Very deep'],
      [1, 'Second top']]))],
    [at('/nested-text'), html('', '<h1>  Many\n\t<span>spaces</span>   inside  </h1><h2><a href="/x">Linked</a> heading</h2><H3>Upper tag</H3>')],
    [at('/titles'), html('<title>  First   title </title><title>Second</title>', headings([[1, 'Only']]))],
    [at('/empty-title'), html('<title>   </title>', headings([[1, 'Only']]))],
    [at('/xhtml'), answer(200, { 'content-type': 'application/xhtml+xml' }, '<html><body><h1>X</h1></body></html>')],
    [at('/upper-type'), answer(200, { 'content-type': 'TEXT/HTML; charset=UTF-8' }, '<h1>Upper</h1>')],
    [at('/no-type'), answer(200, {}, '<h1>No type</h1>')],
    [at('/pdf'), plain('%PDF-1.7', 200, 'application/pdf')],
    [at('/json'), plain('{"h1":"no"}', 200, 'application/json')],
    [at('/empty-200'), answer(200, { 'content-type': 'text/html' }, '')],
    [at('/created'), answer(201, { 'content-type': 'text/html' }, '<h1>Created</h1>')],
    ...[300, 304, 401, 403, 410, 429, 500, 999].map((status) => [at('/status-' + status),
      answer(status, { 'content-type': 'text/html', location: '/good' }, '<h1>Status ' + status + '</h1>')]),
    [at('/moved'), moved('/good')],
    [at('/found'), moved(at('/good'), 302)],
    [at('/see-other'), moved('good', 303)],
    [at('/temporary'), moved('/good', 307)],
    [at('/permanent'), moved('/good', 308)],
    [at('/no-location'), moved(null)],
    ...redirectChain(origin, '/four', 4, html('', headings([[1, 'After four']]))),
    ...redirectChain(origin, '/five', 5, html('', headings([[1, 'After five']]))),
    [at('/loop-a'), moved('/loop-b')],
    [at('/loop-b'), moved('/loop-a')],
    [at('/to-ftp'), moved('ftp://outline.example/file')],
    [at('/to-port'), moved('https://outline.example:8443/good')],
    [at('/to-credentials'), moved('https://user:secret@outline.example/good')],
    [at('/to-other'), moved('https://two.example/home')],
    [at('/to-www'), moved('https://www.outline.example/home')],
    ['https://www.outline.example/home', html('', headings([[1, 'Home on www']]))],
    ['https://two.example/home', html('', headings([[1, 'Two']]))],
    ...many(4, (index) => ['https://s' + (index + 1) + '.example/', moved('https://s' + (index + 2) + '.example/')]),
    ['https://s5.example/', html('', headings([[1, 'Fifth site']]))],
    [at('/slow'), slow(html('', headings([[1, 'Late']])), 11_000)],
    [at('/too-slow'), slow(html('', headings([[1, 'Never']])), 12_000)],
    ...redirectChain(origin, '/slow-hops', 4, html('', headings([[1, 'Never reached']]))).map(([address, route]) => [address, slow(route, 11_000)]),
    [at('/at-limit'), answer(200, { 'content-type': 'text/html' }, sized(2_000_000, '<h1>Large</h1>', 'x', ''))],
    [at('/over-limit'), answer(200, { 'content-type': 'text/html' }, sized(2_000_001, '<h1>Large</h1>', 'x', ''))],
    [at('/over-limit-in-bytes'), answer(200, { 'content-type': 'text/html' }, sized(2_000_001, '<h1>Accents</h1>', 'é', ''))],
    ...Object.keys(networkFailures).map((kind) => [at('/' + kind.replaceAll(' ', '-')), failing(kind)]),
    [at('/emoji-heading'), html('', headings([[1, '😀 Salon 美容室 Салон'], [3, 'שלום ' + '😀'.repeat(40) + ' סוף']]))],
    [at('/latin-1'), answer(200, { 'content-type': 'text/html; charset=iso-8859-1' },
      { base64: Buffer.from('<h1>Café crème</h1>', 'latin1').toString('base64') })],
  ];
  const cases = [
    ['a good outline', at('/good'), (output) => sameList(codesOf(output), ['outline-ok']) && output.title === 'Booking guide'],
    ['no headings', at('/none'), (output) => sameList(codesOf(output), ['no-h1'])],
    ['three H1 headings', at('/many'), (output) => sameList(codesOf(output), ['several-h1'])],
    ['one heading without text', at('/empty-one'), (output) => sameList(codesOf(output), ['empty-heading'])],
    ['an empty H1 still counts as the H1', at('/empty-two'), (output) => sameList(codesOf(output), ['empty-heading'])],
    ['fourteen skipped levels give ten findings, texts cut at 80 units', at('/skips'),
      (output) => codesOf(output).filter((code) => code === 'skipped-level').length === 10 && has(output, 'several-h1')],
    ['501 headings: 500 kept and limited', at('/limited'), (output) => output?.limited === true && output.headings.length === 500],
    ['500 headings exactly are not limited', at('/exactly-500'), (output) => output?.limited === false && output.headings.length === 500],
    ['signs escaped in Markdown and HTML, ids trimmed or null', at('/escapes'), (output) => output?.headings.length === 7],
    ['the text of nested tags and spaces', at('/nested-text'), (output) => output?.headings.length === 3],
    ['the first title counts', at('/titles'), (output) => output?.title === 'First title'],
    ['a blank title is null', at('/empty-title'), (output) => output?.title === null],
    ['an XHTML page', at('/xhtml'), (output) => output?.headings.length === 1],
    ['a content type in capitals', at('/upper-type'), (output) => output?.headings.length === 1],
    ['no content type', at('/no-type'), fails('HTML page')],
    ['a PDF', at('/pdf'), fails('HTML page')],
    ['JSON', at('/json'), fails('HTML page')],
    ['an empty page', at('/empty-200'), (output) => sameList(codesOf(output), ['no-h1'])],
    ['status 201 is read', at('/created'), (output) => output?.status === 201],
    ['status 300 with a destination is not followed', at('/status-300'), fails('HTTP 300')],
    ['status 304', at('/status-304'), fails('HTTP 304')],
    ['status 401 names the firewall', at('/status-401'), fails('bot protection')],
    ['status 403 names the firewall', at('/status-403'), fails('bot protection')],
    ['status 404 of a page nobody made', at('/missing'), fails('HTTP 404')],
    ['status 410', at('/status-410'), fails('HTTP 410')],
    ['status 429', at('/status-429'), fails('HTTP 429')],
    ['status 500', at('/status-500'), fails('HTTP 500')],
    ['status 999', at('/status-999'), fails('HTTP 999')],
    ['a redirect 301 on the site', at('/moved'), (output) => output?.finalUrl === at('/good')],
    ['a redirect 302 to a full address', at('/found'), (output) => output?.finalUrl === at('/good')],
    ['a redirect 303 to a relative address', at('/see-other'), (output) => output?.finalUrl === at('/good')],
    ['a redirect 307', at('/temporary'), (output) => output?.finalUrl === at('/good')],
    ['a redirect 308', at('/permanent'), (output) => output?.finalUrl === at('/good')],
    ['a redirect without its destination', at('/no-location'), fails('missing its destination')],
    ['four redirects on the site are followed', at('/four'), (output) => output?.finalUrl === at('/four-4')],
    ['five redirects on the site are too many', at('/five'), fails('redirect limit')],
    ['a loop of redirects', at('/loop-a'), fails('redirect limit')],
    ['a redirect to ftp', at('/to-ftp'), fails('HTTP and HTTPS')],
    ['a redirect to another port', at('/to-port'), fails('ports 80 and 443')],
    ['a redirect to an address with a password', at('/to-credentials'), fails('without credentials')],
    ['a redirect to another site is followed', at('/to-other'), (output) => output?.finalUrl === 'https://two.example/home'],
    ['a redirect to www of the same site', at('/to-www'), (output) => output?.finalUrl === 'https://www.outline.example/home'],
    ['four sites in a row', 'https://s2.example/', (output) => output?.finalUrl === 'https://s5.example/'],
    ['five sites in a row', 'https://s1.example/', fails('too many sites')],
    ['an answer after 11 seconds is read', at('/slow'), (output) => output?.headings.length === 1],
    ['no answer in 12 seconds', at('/too-slow'), fails('did not answer in time')],
    ['four slow redirects end the 40 seconds of a check', at('/slow-hops'), fails('duration limit')],
    ['a page of 2,000,000 bytes is read', at('/at-limit'), (output) => output?.headings.length === 1],
    ['a page of 2,000,001 bytes is not', at('/over-limit'), fails('2 MB')],
    ['the limit counts bytes, not signs', at('/over-limit-in-bytes'), fails('2 MB')],
    ['the connection is refused', at('/connection-refused'), fails('refused the connection')],
    ['the connection is closed', at('/connection-reset'), fails('closed the connection')],
    ['the connection is not made in time', at('/connect-timeout'), fails('did not answer in time')],
    ['the headers do not come in time', at('/headers-timeout'), fails('did not answer in time')],
    ['an expired certificate', at('/certificate-expired'), fails('expired')],
    ['a certificate for another name', at('/certificate-for-another-name'), fails('does not cover')],
    ['a certificate that cannot be verified', at('/certificate-not-verified'), fails('could not be verified')],
    ['a self-signed certificate', at('/self-signed-certificate'), fails('self-signed')],
    ['a self-signed certificate in the chain', at('/self-signed-certificate-in-the-chain'), fails('self-signed')],
    ['a failure of another kind is never shown', at('/socket-closed'), (_output, error) => error === 'The address could not be fetched.'],
    ['a name that does not resolve', 'https://gone-name.example/', fails('does not resolve')],
    ['a name server that never answers', 'https://silent-name.example/', fails('right now')],
    ['a name server that fails shows the raw text', 'https://failing-name.example/', fails('EAI_FAIL')],
    ['a name that resolves to a private address', 'https://inside.example/', fails('public internet addresses')],
    ['a name with a public and a private address', 'https://mixed.example/', fails('public internet addresses')],
    ['a private address typed as such', 'http://10.0.0.8/', fails('public internet addresses')],
    ['headings in several scripts and emoji', at('/emoji-heading'), (output) => output?.headings.length === 2],
    ['a page in Latin-1 is read as UTF-8', at('/latin-1'), (output) => output?.headings[0].text.includes('�')],
  ];
  return { routes, cases };
}

function crawlerSites() {
  const routes = [
    ['https://rules.example/robots.txt', plain('User-agent: EverPinler\nDisallow: /private\n\nUser-agent: *\nDisallow: /')],
    ['https://rules.example/open', html('', headings([[1, 'Open']]))],
    ['https://rules.example/private/a', html('', headings([[1, 'Private']]))],
    ['https://delay.example/robots.txt', plain('User-agent: *\nCrawl-delay: 6')],
    ['https://delay.example/page', html('', headings([[1, 'Delayed']]))],
    ['https://delay-five.example/robots.txt', plain('User-agent: *\nCrawl-delay: 5')],
    ['https://delay-five.example/page', html('', headings([[1, 'Five seconds are allowed']]))],
    ['https://robots-down.example/robots.txt', plain('Down', 500)],
    ['https://robots-down.example/page', html('', headings([[1, 'Unreachable']]))],
    ['https://robots-forbidden.example/robots.txt', plain('No', 403)],
    ['https://robots-forbidden.example/page', html('', headings([[1, 'Forbidden robots']]))],
    ['https://robots-gone.example/robots.txt', plain('', 410)],
    ['https://robots-gone.example/page', html('', headings([[1, 'Gone robots']]))],
    ['https://robots-partial.example/robots.txt', plain('User-agent: *\nDisallow: /', 206)],
    ['https://robots-partial.example/page', html('', headings([[1, 'Read anyway']]))],
    ['https://robots-moved.example/robots.txt', moved('/rules/robots.txt')],
    ['https://robots-moved.example/rules/robots.txt', plain('User-agent: EverPinler\nDisallow: /secret')],
    ['https://robots-moved.example/secret', html('', headings([[1, 'Secret']]))],
    ['https://robots-away.example/robots.txt', moved('https://elsewhere.example/robots.txt')],
    ['https://robots-away.example/page', html('', headings([[1, 'Away']]))],
    ['https://robots-no-location.example/robots.txt', moved(null)],
    ['https://robots-no-location.example/page', html('', headings([[1, 'No location']]))],
    ...redirectChain('https://robots-four.example', '/robots.txt', 4, plain('User-agent: *\nDisallow: /page')),
    ['https://robots-four.example/page', html('', headings([[1, 'Four']]))],
    ...redirectChain('https://robots-five.example', '/robots.txt', 5, plain('User-agent: *\nDisallow:')),
    ['https://robots-five.example/page', html('', headings([[1, 'Five']]))],
    ['https://robots-huge.example/robots.txt', plain(sized(2_000_001, 'User-agent: *\nDisallow: /a\n', '#', '\n'))],
    ['https://robots-huge.example/page', html('', headings([[1, 'Huge robots']]))],
  ];
  const cases = [
    ['robots.txt does not allow the crawler', 'https://rules.example/private/a', fails("robots.txt does not allow Pinler's crawler (EverPinler)")],
    ['robots.txt allows the crawler its own path', 'https://rules.example/open', (output) => output?.headings.length === 1],
    ['a crawl delay above five seconds', 'https://delay.example/page', fails('crawl delay')],
    ['a crawl delay of five seconds', 'https://delay-five.example/page', (output) => output?.headings.length === 1],
    ['robots.txt answers 500', 'https://robots-down.example/page', fails('crawl permissions')],
    ['robots.txt answers 403', 'https://robots-forbidden.example/page', fails('crawl permissions')],
    ['robots.txt answers 410', 'https://robots-gone.example/page', (output) => output?.headings.length === 1],
    ['robots.txt answers 206: its rules are not read', 'https://robots-partial.example/page', (output) => output?.headings.length === 1],
    ['robots.txt moved on its site', 'https://robots-moved.example/secret', fails('robots.txt does not allow')],
    ['robots.txt moved to another site', 'https://robots-away.example/page', fails('ports 80 and 443')],
    ['robots.txt moved without a destination', 'https://robots-no-location.example/page', fails('crawl permissions')],
    ['robots.txt behind four redirects', 'https://robots-four.example/page', fails('robots.txt does not allow')],
    ['robots.txt behind five redirects', 'https://robots-five.example/page', fails('crawl permissions')],
    ['robots.txt of 2,000,001 bytes', 'https://robots-huge.example/page', fails('2 MB')],
  ];
  return { routes, cases };
}

function sitemapSites() {
  const origin = 'https://maps.example';
  const at = (path) => origin + path;
  const pictures = ' xmlns:image="http://www.google.com/schemas/sitemap-image/1.1" xmlns:video="http://www.google.com/schemas/sitemap-video/1.1"';
  const entries = (count) => answer(200, { 'content-type': 'application/xml' }, { pieces: ['<urlset xmlns="' + sitemapSpace + '">',
    '<url><loc>', { count, before: at('/p'), between: '</loc></url><url><loc>' }, '</loc></url></urlset>'] });
  const opening = '<urlset xmlns="' + sitemapSpace + '"><url><loc>' + at('/large') + '</loc></url>';
  const heavy = (index) => answer(200, { 'content-type': 'application/xml' }, sized(9_000_000, '<urlset xmlns="' + sitemapSpace + '"><url><loc>'
    + 'https://heavy.example/h' + index + '</loc></url>', 'x', '</urlset>'));
  const routes = [
    [at('/robots.txt'), plain('User-agent: *\nDisallow: /blocked\nSitemap: ' + at('/index.xml') + '\nSitemap: ' + at('/index.xml')
      + '\nSitemap: https://elsewhere.example/s.xml\nSitemap: https://maps.example:8443/port.xml')],
    [at('/index.xml'), sitemapIndex([at('/pages.xml'), at('/pictures.xml'), at('/pages.xml'), at('/missing.xml'), at('/moved.xml'),
      at('/blocked/s.xml'), 'not an address', at('/deep-index.xml')])],
    [at('/pages.xml'), urlset([at('/a'), at('/b'), at('/a'), at('/a#part'), 'https://elsewhere.example/c', '  ' + at('/spaces') + '  ', '',
      'ftp://maps.example/file', at('/' + 'x'.repeat(2050)), 'https://www.maps.example/www-page', 'https://shop.maps.example/sub'])],
    [at('/pictures.xml'), xml('<urlset xmlns="' + sitemapSpace + '"' + pictures + '><url><loc>' + at('/gallery') + '</loc><image:image>'
      + '<image:loc>' + at('/pic.png') + '</image:loc></image:image><video:video><video:content_loc>' + at('/v.mp4')
      + '</video:content_loc></video:video></url><url><loc>' + at('/one') + '</loc><loc>' + at('/two') + '</loc></url>'
      + '<url><loc>' + at('/split') + '<b>x</b></loc></url><url><loc><![CDATA[' + at('/cdata') + ']]></loc></url>'
      + '<url><loc>' + at('/caf&#233;') + '</loc></url></urlset>')],
    [at('/moved.xml'), moved(at('/pages.xml'))],
    [at('/away.xml'), moved('https://elsewhere.example/sitemap.xml')],
    [at('/deep-index.xml'), sitemapIndex([at('/deeper-index.xml')])],
    [at('/deeper-index.xml'), sitemapIndex([at('/deepest-index.xml')])],
    [at('/deepest-index.xml'), sitemapIndex([at('/never.xml')])],
    [at('/broken.xml'), xml('<urlset xmlns="' + sitemapSpace + '"><url><loc>' + at('/a') + '</loc></url>')],
    [at('/doctype.xml'), xml('<!DOCTYPE urlset><urlset xmlns="' + sitemapSpace + '"></urlset>')],
    [at('/feed.xml'), xml('<rss><channel><item><link>' + at('/a') + '</link></item></channel></rss>')],
    [at('/empty.xml'), xml('')],
    [at('/no-entries.xml'), xml('<urlset xmlns="' + sitemapSpace + '"></urlset>')],
    [at('/other-space.xml'), xml('<urlset xmlns="https://other.example/ns"><url><loc>' + at('/a') + '</loc></url></urlset>')],
    [at('/no-space.xml'), xml('<urlset><url><loc>' + at('/plain') + '</loc></url></urlset>')],
    [at('/entity.xml'), xml('<urlset xmlns="' + sitemapSpace + '"><url><loc>' + at('/&nbsp;') + '</loc></url></urlset>')],
    [at('/deep-tags.xml'), xml('<urlset xmlns="' + sitemapSpace + '">' + '<x>'.repeat(64) + '</x>'.repeat(64) + '</urlset>')],
    [at('/text.xml'), plain('https://maps.example/a\nhttps://maps.example/b')],
    [at('/sitemap-page'), html('<title>Sitemap</title>', links([['/a', 'A']]))],
    [at('/server-error.xml'), xml('Oops', 500)],
    [at('/reset.xml'), failing('connection reset')],
    [at('/at-limit.xml'), answer(200, { 'content-type': 'application/xml' }, sized(10_000_000, opening, 'x', '</urlset>'))],
    [at('/over-limit.xml'), answer(200, { 'content-type': 'application/xml' }, sized(10_000_001, opening, 'x', '</urlset>'))],
    [at('/over-limit-in-bytes.xml'), answer(200, { 'content-type': 'application/xml' }, sized(10_000_001, opening, 'é', '</urlset>'))],
    [at('/entries.xml'), entries(5001)],
    [at('/exact.xml'), entries(5000)],
    [at('/documents.xml'), sitemapIndex(many(30, (index) => at('/part-' + index + '.xml')))],
    ...many(30, (index) => [at('/part-' + index + '.xml'), urlset([at('/page-' + index)])]),
    [at('/redirecting.xml'), sitemapIndex(many(20, (index) => at('/hop-' + index + '.xml')))],
    ...many(20, (index) => [at('/hop-' + index + '.xml'), moved('/landing-' + index + '.xml')]),
    ...many(20, (index) => [at('/landing-' + index + '.xml'), urlset([at('/landed-' + index)])]),
    ['https://plain.example/robots.txt', plain('User-agent: *\nDisallow:')],
    ['https://plain.example/sitemap.xml', urlset(['https://plain.example/home', 'https://www.plain.example/www-page', 'https://sub.plain.example/x'])],
    ...noRobots('nomap.example'),
    ['https://declared-bad.example/robots.txt', plain('Sitemap: /relative.xml\nSitemap: https://other.example/s.xml')],
    ['https://robots-down-map.example/robots.txt', plain('Down', 503)],
    ['https://many-declared.example/robots.txt', plain(many(101, (index) => 'Sitemap: https://many-declared.example/s' + index + '.xml').join('\n'))],
    ...many(25, (index) => ['https://many-declared.example/s' + index + '.xml', urlset(['https://many-declared.example/m' + index])]),
    ['https://heavy.example/robots.txt', plain(many(6, (index) => 'Sitemap: https://heavy.example/heavy-' + index + '.xml').join('\n'))],
    ...many(6, (index) => ['https://heavy.example/heavy-' + index + '.xml', heavy(index)]),
  ];
  const results = (output) => output?.sitemaps.map((sitemap) => sitemap.result) ?? [];
  const cases = [
    ['robots.txt declares an index with every kind of entry', at('/'),
      (output) => output?.source === 'robots.txt' && results(output).includes('Already read') && output.notes.includes('Sitemap index depth limit reached.')],
    ['an address ending in .xml is read as the sitemap', at('/pages.xml'), (output) => output?.source === 'configured' && output.skippedLocations > 0],
    ['a sitemap with pictures and videos lists the pages only', at('/pictures.xml'),
      (output) => output?.urls.includes(at('/gallery')) && !output.urls.includes(at('/pic.png'))],
    ['an HTML page with sitemap in its path is read as a sitemap, and its doctype refused', at('/sitemap-page'),
      fails('document type declaration')],
    ['a site without sitemaps in robots.txt: the usual address', 'https://plain.example/', (output) => output?.source === 'conventional'],
    ['no sitemap at the usual address', 'https://nomap.example/', fails('HTTP 404')],
    ['robots.txt declares only sitemaps nobody may read', 'https://declared-bad.example/', fails('Enter the sitemap address directly')],
    ['robots.txt answers 503', 'https://robots-down-map.example/', fails('Enter the sitemap address directly')],
    ['a sitemap that is not well formed', at('/broken.xml'), fails('well-formed')],
    ['a sitemap with a document type', at('/doctype.xml'), fails('document type declaration')],
    ['a feed instead of a sitemap', at('/feed.xml'), fails('well-formed')],
    ['an empty answer', at('/empty.xml'), fails('did not contain a urlset')],
    ['a sitemap without entries', at('/no-entries.xml'), (output) => output?.urls.length === 0],
    ['a sitemap of another name space', at('/other-space.xml'), fails('well-formed')],
    ['a sitemap without a name space', at('/no-space.xml'), (output) => output?.urls.length === 1],
    ['an entity XML does not know', at('/entity.xml'), fails('well-formed')],
    ['tags 65 deep', at('/deep-tags.xml'), fails('well-formed')],
    ['a list of addresses as text', at('/text.xml'), fails('well-formed')],
    ['a sitemap that answers 500', at('/server-error.xml'), fails('HTTP 500')],
    ['a connection closed while reading the sitemap shows the raw text', at('/reset.xml'), fails('fetch failed')],
    ['a sitemap of 10,000,000 bytes is read', at('/at-limit.xml'), (output) => output?.urls.length === 1],
    ['a sitemap of 10,000,001 bytes is not', at('/over-limit.xml'), fails('byte limit')],
    ['the sitemap limit counts bytes, not signs', at('/over-limit-in-bytes.xml'), fails('byte limit')],
    ['a sitemap robots.txt does not allow shows the raw text', at('/blocked/s.xml'), fails('Crawl disallowed by robots.txt.')],
    ['a sitemap that redirects to another site shows the raw text', at('/away.xml'), fails('limited to public pages on the project domain')],
    ['5,001 entries: 5,000 kept and limited', at('/entries.xml'), (output) => output?.urls.length === 5000 && output.limited === true],
    ['5,000 entries exactly are not limited', at('/exact.xml'), (output) => output?.urls.length === 5000 && output.limited === false],
    ['an index of 30 sitemaps reaches the limit of 25 documents', at('/documents.xml'),
      (output) => output?.limited === true && output.notes.includes('Sitemap document limit reached.')],
    ['sitemaps that redirect use up the 30 requests', at('/redirecting.xml'),
      (output) => output?.sitemaps.some((sitemap) => sitemap.reason === 'The HTTP request limit was reached.')],
    ['robots.txt declares 101 sitemaps', 'https://many-declared.example/', (output) => output?.notes.includes('Robots sitemap declaration limit reached.')],
    ['six sitemaps of 9 MB use up the 40 MB of a check', 'https://heavy.example/',
      (output) => output?.sitemaps.some((sitemap) => sitemap.reason === 'The total transfer limit was reached.') && output.urls.length > 0],
  ];
  return { routes, cases };
}

function canonicalSites() {
  const origin = 'https://canon.example';
  const at = (path) => origin + path;
  const link = (href, rel = 'canonical') => '<link rel="' + rel + '" href="' + href + '">';
  const meta = (name, content) => '<meta name="' + name + '" content="' + content + '">';
  // The old finding cuts a canonical at 200 UTF-16 units; the emoji sits on that cut.
  const longRelative = '/' + 'w'.repeat(198) + '😀tail';
  const longInvalid = 'https://[' + 'w'.repeat(190) + '😀tail';
  const self = (path) => [at(path), html(link(at(path)))];
  const routes = [
    ...noRobots('canon.example', 'other-canon.example', 'www.canon.example'),
    ['http://canon.example/robots.txt', notFound],
    self('/self'),
    [at('/self-relative'), html(link('/self-relative'))],
    [at('/missing'), html('<title>No canonical</title>')],
    [at('/two'), html(link(at('/a')) + link(at('/b')))],
    [at('/repeated'), html(link(at('/repeated')) + link('/repeated') + link(at('/repeated#part')))],
    [at('/invalid'), html(link('https://[bad'))],
    [at('/invalid-long'), html(link(longInvalid))],
    [at('/empty-href'), html('<link rel="canonical" href="">')],
    [at('/no-href'), html('<link rel="canonical">')],
    [at('/body'), html('', link(at('/body')))],
    [at('/relative'), html(link('relative-target'))],
    [at('/relative-long'), html(link(longRelative))],
    [at('/relative-target'), html('<title>Target</title>')],
    [at('/cross'), html(link('https://other-canon.example/page'))],
    ['https://other-canon.example/page', html('<title>Other</title>')],
    [at('/www'), html(link('https://www.canon.example/www'))],
    ['https://www.canon.example/www', html(link('https://www.canon.example/www'))],
    [at('/insecure'), html(link('http://canon.example/insecure'))],
    ['http://canon.example/insecure', html(link(at('/insecure')))],
    [at('/base'), html('<base href="https://canon.example/folder/">' + link('page'))],
    self('/folder/page'),
    [at('/bad-base'), html('<base href="https://[bad">' + link('/bad-base'))],
    [at('/header'), answer(200, { 'content-type': 'text/html', link: '<' + at('/header') + '>; rel="canonical"' }, '<html></html>')],
    [at('/header-forms'), answer(200, { 'content-type': 'text/html', link: '<' + at('/a') + '>; rel=preload, <' + at('/header-forms')
      + '>; rel=Canonical, </header-forms>; rel="alternate canonical"' }, '<html></html>')],
    [at('/header-twice'), answer(200, [['content-type', 'text/html'], ['link', '<' + at('/x') + '>; rel="canonical"'],
      ['link', '<' + at('/y') + '>; rel="canonical"']], '<html></html>')],
    [at('/header-and-tag'), answer(200, { 'content-type': 'text/html', link: '<' + at('/x') + '>; rel="canonical"' },
      '<html><head>' + link(at('/y')) + '</head></html>')],
    [at('/rel-words'), html(link(at('/rel-words'), 'alternate Canonical') + link(at('/z'), 'canonicalx'))],
    [at('/gone'), html(link(at('/nowhere')))],
    [at('/hidden'), html(link(at('/noindex')))],
    [at('/noindex'), html(meta('robots', 'noindex, follow'))],
    [at('/to-moved'), html(link(at('/moves')))],
    [at('/moves'), moved(at('/final'))],
    self('/final'),
    [at('/unreachable'), html(link(at('/broken-target')))],
    [at('/broken-target'), failing('connection reset')],
    [at('/private-target'), html(link('http://10.0.0.8/'))],
    ...many(7, (index) => [at('/chain-' + (index + 1)), html(link(at('/chain-' + Math.min(index + 2, 7))))]),
    [at('/short-chain'), html(link(at('/hop')))],
    [at('/hop'), html(link(at('/end')))],
    self('/end'),
    [at('/loop-1'), html(link(at('/loop-2')))],
    [at('/loop-2'), html(link(at('/loop-1')))],
    [at('/noindex-self'), html(meta('robots', 'noindex') + link(at('/noindex-self')))],
    [at('/noindex-other'), html(meta('googlebot', 'NONE') + link(at('/final')))],
    [at('/noindex-header'), html(link(at('/final')), '', { 'x-robots-tag': 'noindex' })],
    [at('/noindex-missing'), html(meta('ROBOTS', 'noindex'))],
    [at('/directives'), html(meta('robots', 'max-snippet:50') + meta('googlebot', 'nofollow') + link(at('/directives')), '',
      { 'x-robots-tag': 'noarchive' })],
    [at('/not-html-target'), html(link(at('/file.pdf')))],
    [at('/file.pdf'), plain('%PDF', 200, 'application/pdf')],
    [at('/target-404-html'), html(link(at('/status-404')))],
    [at('/status-404'), plain('<html><head>' + link(at('/elsewhere')) + '</head></html>', 404, 'text/html')],
    [at('/slow-target'), html(link(at('/too-slow')))],
    [at('/too-slow'), slow(html(link(at('/too-slow'))), 12_000)],
    ...many(6, (index) => [at('/slow-chain-' + index), slow(html(link(at('/slow-chain-' + (index + 1)))), 11_000)]),
    [at('/redirected-page'), moved(at('/self'))],
  ];
  const only = (...codes) => (output) => sameList(codesOf(output), codes);
  const cases = [
    ['a canonical to the page itself', at('/self'), only('self')],
    ['a relative canonical to the page itself', at('/self-relative'), only('relative', 'self')],
    ['no canonical', at('/missing'), only('missing')],
    ['two canonicals', at('/two'), only('conflicting')],
    ['the same canonical three times', at('/repeated'), (output) => has(output, 'repeated') && has(output, 'self')],
    ['a canonical that is no address', at('/invalid'), only('invalid')],
    ['a long canonical that is no address is cut at 200 units', at('/invalid-long'), only('invalid')],
    ['a canonical with an empty address', at('/empty-href'), (output) => output?.declarations.length === 1],
    ['a canonical without an address', at('/no-href'), (output) => output?.declarations.length === 1],
    ['a canonical inside the body', at('/body'), (output) => has(output, 'in-body')],
    ['a relative canonical', at('/relative'), only('relative')],
    ['a long relative canonical is cut at 200 units', at('/relative-long'), (output) => has(output, 'relative')],
    ['a canonical on another site', at('/cross'), only('cross-domain')],
    ['a canonical on www of the same site', at('/www'), (output) => !has(output, 'cross-domain') && output.chain.length === 1],
    ['an HTTPS page names an HTTP canonical that names it back', at('/insecure'), (output) => has(output, 'insecure') && has(output, 'loop')],
    ['the base address counts', at('/base'), (output) => output?.declarations[0].resolved === at('/folder/page')],
    ['a base address that is no address is left out', at('/bad-base'), only('relative', 'self')],
    ['a canonical in the Link header', at('/header'), only('self')],
    ['the forms of the Link header', at('/header-forms'), (output) => output?.declarations.length === 2],
    ['two Link headers', at('/header-twice'), only('conflicting')],
    ['a canonical in the header and another in a tag', at('/header-and-tag'), only('conflicting')],
    ['the words of rel', at('/rel-words'), (output) => output?.declarations.length === 1],
    ['the target answers 404', at('/gone'), only('target-status')],
    ['the target is noindex', at('/hidden'), only('target-noindex')],
    ['the target redirects', at('/to-moved'), only('target-redirects')],
    ['the target cannot be read', at('/unreachable'), only('target-unreachable')],
    ['the target is on a private address', at('/private-target'), (output) => has(output, 'target-unreachable')],
    ['a chain longer than five pages stops after five', at('/chain-1'), (output) => has(output, 'chain') && output.chain.length === 5],
    ['a chain of two pages', at('/short-chain'), only('chain')],
    ['two pages name each other', at('/loop-1'), only('loop')],
    ['noindex with a canonical to itself', at('/noindex-self'), only('self')],
    ['noindex by googlebot with a canonical elsewhere', at('/noindex-other'), (output) => has(output, 'noindex-conflict')],
    ['noindex by header with a canonical elsewhere', at('/noindex-header'), (output) => has(output, 'noindex-conflict')],
    ['noindex without a canonical', at('/noindex-missing'), only('missing')],
    ['robots directives from the header and both meta names', at('/directives'), (output) => output?.robots === 'noarchive, max-snippet:50, nofollow'],
    ['a target that is no HTML page gives no finding', at('/not-html-target'), (output) => output?.findings.length === 0],
    ['the target answers 404 with a canonical in it', at('/target-404-html'), only('target-status')],
    ['a target with no answer in 12 seconds', at('/slow-target'), only('target-unreachable')],
    ['slow pages of a chain end the 40 seconds and the whole check', at('/slow-chain-0'), fails('duration limit')],
    ['the page itself redirects', at('/redirected-page'), only('self')],
    ['the page answers 404', at('/nothing-here'), fails('HTTP 404')],
  ];
  return { routes, cases };
}

function robotsFileSites() {
  const at = (host, path) => 'https://' + host + path;
  const routes = [
    [at('live.example', '/robots.txt'), plain('User-agent: *\nDisallow: /cart\nSitemap: https://live.example/s.xml')],
    [at('gone.example', '/robots.txt'), plain('', 410)],
    [at('server.example', '/robots.txt'), plain('Down', 500)],
    [at('teapot.example', '/robots.txt'), plain('No', 418)],
    [at('hop.example', '/robots.txt'), moved('/real-robots.txt')],
    [at('hop.example', '/real-robots.txt'), plain('User-agent: *\nAllow: /')],
    [at('away.example', '/robots.txt'), moved('https://cdn.example/robots/away.txt', 302)],
    [at('cdn.example', '/robots/away.txt'), plain('User-agent: *\nDisallow: /from-cdn')],
    [at('nowhere.example', '/robots.txt'), moved(null)],
    [at('ftp-robots.example', '/robots.txt'), moved('ftp://ftp-robots.example/robots.txt')],
    ...redirectChain('https://chain-robots.example', '/robots.txt', 6, plain('User-agent: *\nDisallow: /six')),
    ...redirectChain('https://five-robots.example', '/robots.txt', 5, plain('User-agent: *\nDisallow: /five')),
    [at('html-robots.example', '/robots.txt'), html('<title>Not found</title>', '<h1>Page not found</h1>')],
    [at('bom-robots.example', '/robots.txt'), plain('﻿User-agent: *\r\nDisallow: /café\r\n')],
  ];
  const cases = [
    ['a robots file is read', 'https://live.example/shop/item', (output) => output?.text.includes('Disallow')],
    ['404 is an empty file', 'https://nomap.example/', (output) => output?.text === '' && output.status === 404],
    ['410 is an empty file', 'https://gone.example/', (output) => output?.text === '' && output.status === 410],
    ['500 is a full block', 'https://server.example/', fails('HTTP 500')],
    ['418 is called a server error too', 'https://teapot.example/', fails('HTTP 418')],
    ['a redirect on the site', 'https://hop.example/', (output) => output?.source === 'https://hop.example/real-robots.txt'],
    ['a redirect to another site is followed', 'https://away.example/', (output) => output?.source === 'https://cdn.example/robots/away.txt'],
    ['a redirect without its destination', 'https://nowhere.example/', fails('HTTP 301')],
    ['a redirect to ftp', 'https://ftp-robots.example/', fails('HTTP and HTTPS')],
    ['five redirects are followed', 'https://five-robots.example/', (output) => output?.text.includes('five')],
    ['six redirects are too many', 'https://chain-robots.example/', fails('more than 5 times')],
    ['a page of HTML is read as the text', 'https://html-robots.example/', (output) => output?.text.includes('<h1>')],
    ['a byte order mark and line ends stay as sent', 'https://bom-robots.example/', (output) => output?.text.startsWith('﻿')],
    ['a name server that never answers', 'https://silent-name.example/', fails('right now')],
    ['a private address', 'https://inside.example/', fails('public internet addresses')],
    ['a site on another port', 'https://live.example:8080/', fails('ports 80 and 443')],
    ['robots.txt of 2,000,001 bytes', 'https://robots-huge.example/', fails('2 MB')],
  ];
  return { routes, cases };
}

function linkSites() {
  const origin = 'https://links.example';
  const at = (path) => origin + path;
  const skippedHrefs = ['mailto:a@links.example', 'tel:+100', 'sms:+100', 'javascript:void(0)', 'data:text/plain,x', 'ftp://links.example/f',
    'file:///etc/hosts', 'blob:https://links.example/x', '#top', '', '   ', 'MAILTO:B@links.example', 'https://[bad'];
  // The old link text is cut at 120 UTF-16 units; the emoji sits on that cut.
  const longText = 'Read the whole story '.repeat(6).slice(0, 119) + '😀 end';
  const home = html('<title>Links</title>', links([
    ['/ok', 'OK'], ['/ok#again', 'Again'], ['/ok?x=1', 'Query'], ['/gone', 'Gone'], ['/old', 'Old'], ['/no-location', 'No location'],
    ['/five', 'Five redirects'], ['/six', 'Six redirects'], ['/server', 'Server'], ['/s401', '401'], ['/s403', '403'], ['/s429', '429'],
    ['/s999', '999'], ['/s304', '304'], ['/s204', '204'], ['https://partner.example/x', 'Partner'], ['https://gone-name.example/', 'No name'],
    ['https://reset.example/', 'Reset'], ['https://inside.example/', 'Private'], ['/to-ftp', 'FTP'], ['/ok', 'OK again'],
    ['/long', '  ' + longText + '  '], ['//protocol.example/relative', 'Protocol relative'], ['HTTPS://LINKS.EXAMPLE/ok', 'Capitals'],
    ['/', 'Home'], ['https://www.links.example/www', 'www'], ['https://links.example:8443/port', 'Port'],
    ...skippedHrefs.map((href, index) => [href, 'Skipped ' + index]),
  ]) + '<map><area href="/area" alt="Area"><area href="#map"></map><a>No href</a><a href="/a b">Space</a>');
  const routes = [
    ...noRobots('links.example', 'cap.example', 'many.example', 'requests.example', 'slow-site.example', 'wide.example', 'id.other.example'),
    [at('/'), home],
    [at('/ok'), plain('')],
    [at('/ok?x=1'), plain('')],
    [at('/old'), moved('/ok', 308)],
    [at('/no-location'), moved(null, 302)],
    ...redirectChain(origin, '/five', 5, plain('')),
    ...redirectChain(origin, '/six', 6, plain('')),
    [at('/server'), plain('Oops', 500)],
    ...[401, 403, 429, 999, 204].map((status) => [at('/s' + status), plain('', status)]),
    [at('/s304'), answer(304, {}, '')],
    [at('/long'), plain('')],
    [at('/area'), plain('')],
    [at('/a%20b'), plain('')],
    [at('/to-ftp'), moved('ftp://links.example/file')],
    ['https://www.links.example/www', plain('')],
    ['https://partner.example/x', plain('')],
    ['https://protocol.example/relative', plain('')],
    ['https://reset.example/', failing('connection reset')],
    ['https://cap.example/', html('', links(many(160, (index) => ['/c' + index, 'C' + index])))],
    ['https://many.example/', html('', links([['https://hop-host.example/go', 'Go'],
      ...many(60, (index) => ['https://target-host.example/p' + index, 'P' + index])]))],
    ['https://hop-host.example/go', moved('https://target-host.example/landing', 302)],
    ...many(60, (index) => ['https://target-host.example/p' + index, plain('')]),
    ['https://target-host.example/landing', plain('')],
    ['https://requests.example/', html('', links(many(150, (index) => ['/r' + index, 'R' + index])))],
    ...many(150, (index) => redirectChain('https://requests.example', '/r' + index, 5, plain(''))).flat(),
    ['https://site.example/robots.txt', plain('User-agent: *\nDisallow: /admin')],
    ['https://site.example/', html('', links([['/a', 'A'], ['/b', 'B'], ['/admin/x', 'Admin'], ['/report.pdf', 'PDF'], ['/login', 'Sign in'],
      ['/not-html', 'Not HTML'], ['/broken-page', 'Broken page'], ['/data.json', 'Data'], ['https://partner.example/x', 'Partner']]))],
    ['https://site.example/a', html('', links([['/missing', 'Missing'], ['/b', 'B'], ['/c', 'C']]))],
    ['https://site.example/b', html('', links([['/missing', 'Missing again'], ['/c', 'C'], ['/d', 'D']]))],
    ['https://site.example/c', html('', links([['/missing', 'Third'], ['/e', 'E'], ['/f', 'F']]))],
    ['https://site.example/d', html('', links([['/missing', 'Fourth'], ['/g', 'G']]))],
    ['https://site.example/e', html('', links([['/missing', 'Fifth']]))],
    ['https://site.example/f', html('', links([['/missing', 'Sixth'], ['/moved-page', 'Moved']]))],
    ['https://site.example/g', html('', links([['/missing', 'Seventh']]))],
    ['https://site.example/moved-page', moved('/g')],
    ['https://site.example/admin/x', html('', '<h1>Admin</h1>')],
    ['https://site.example/report.pdf', plain('%PDF', 200, 'application/pdf')],
    ['https://site.example/data.json', plain('{}', 200, 'application/json')],
    ['https://site.example/login', moved('https://id.other.example/login', 302)],
    ['https://site.example/not-html', plain('text', 200, 'text/plain')],
    ['https://site.example/broken-page', plain('Oops', 500, 'text/html')],
    ['https://id.other.example/login', html('', links([['https://id.other.example/help', 'Help']]))],
    ['https://slow-site.example/', html('', links([...many(8, (index) => ['/p' + index, 'P' + index]), ['https://partner.example/x', 'Partner']]))],
    ...many(8, (index) => ['https://slow-site.example/p' + index, slow(html('', links([['/q' + index, 'Q' + index]])), 11_000)]),
    ['https://wide.example/', html('', links(many(190, (index) => ['/w' + index, 'W' + index])))],
    ['https://wide.example/w0', html('', links(many(20, (index) => ['/w0-' + index, 'Inner ' + index])))],
  ];
  const outcomes = (output) => new Set(output?.links.map((found) => found.outcome) ?? []);
  const page = (typed) => [typed, { scope: 'page' }];
  const site = (typed, maxPages) => [typed, { scope: 'site', maxPages }];
  const cases = [
    ['every kind of link on one page', page(at('/')),
      (output) => ['ok', 'redirected', 'broken', 'blocked', 'error'].every((outcome) => outcomes(output).has(outcome))],
    ['more than 150 distinct links on a page', page('https://cap.example/'),
      (output) => output?.links.length === 150 && output.notes.includes('Only the first 150 distinct links were checked.')],
    ['at most 50 requests to one other site, redirects included', page('https://many.example/'), (output) => output?.summary.notChecked === 11],
    ['the 320 requests of a page check run out', page('https://requests.example/'),
      (output) => output?.links.some((found) => found.reason === 'The HTTP request limit was reached.')],
    ['a site of three pages', site('https://site.example/', 3), (output) => output?.pages.length === 3 && output.limits.pagesLimited === true],
    ['a site of ten pages', site('https://site.example/', 10), (output) => output?.pages.length === 10],
    ['a site of one page', site('https://site.example/', 1), (output) => output?.pages.length === 1],
    ['a site without a page count reads up to ten', site('https://site.example/', undefined), (output) => output?.limits.pages === 10],
    ['the 75 seconds of a site check end during the crawl', site('https://slow-site.example/', 10),
      (output) => output?.notes.includes('The crawl duration limit was reached.') && outcomes(output).has('not checked')],
    ['more than 200 distinct links on a site', site('https://wide.example/', 2),
      (output) => output?.links.length === 200 && output.notes.includes('Only the first 200 distinct links were checked.')],
    ['0 pages', site('https://site.example/', 0), fails('Choose from 1 to 10 pages.')],
    ['11 pages', site('https://site.example/', 11), fails('Choose from 1 to 10 pages.')],
    ['1.5 pages', site('https://site.example/', 1.5), fails('Choose from 1 to 10 pages.')],
    ['a page count of null', site('https://site.example/', null), fails('Choose from 1 to 10 pages.')],
    ['the page count is not read for one page', ['https://site.example/', { scope: 'page', maxPages: 99 }], (output) => output?.limits.pages === 1],
    ['the first page is no HTML page', page('https://site.example/not-html'), fails('HTML page')],
    ['the first page redirects to another site', page('https://site.example/login'), (output) => output?.finalUrl === 'https://id.other.example/login'],
  ];
  return { routes, cases };
}

// What the made-up name server answers: a list of addresses or a failure. Every other name has `publicAddress`.
export const names = {
  'gone-name.example': 'not found',
  'failing-name.example': 'name server failure',
  'silent-name.example': 'no answer',
  'inside.example': ['10.0.0.8'],
  'mixed.example': [publicAddress, '192.168.1.4'],
};

// The made-up web: one table of addresses for every case of this file.
export function madeUpWeb() {
  const parts = { outline: outlineSite(), crawler: crawlerSites(), sitemaps: sitemapSites(), canonical: canonicalSites(),
    robotsFile: robotsFileSites(), links: linkSites() };
  const routes = {};
  for (const part of Object.values(parts)) {
    for (const [address, route] of part.routes) {
      if (address in routes) throw new Error('The made-up web answers ' + address + ' twice.');
      routes[address] = route;
    }
  }
  return { parts, routes };
}

// The checks measure their time with `performance.now`; here it stands still and only a slow answer moves it on.
const clock = { now: 0 };

function networkError(kind) {
  const code = networkFailures[kind];
  if (code === undefined) throw new Error('The made-up web has no failure named "' + kind + '".');
  return new TypeError('fetch failed', { cause: Object.assign(new Error(code), { code }) });
}

function bodyBytes(body) {
  if (typeof body === 'string') return Buffer.from(body, 'utf8');
  if (body.base64 !== undefined) return Buffer.from(body.base64, 'base64');
  return Buffer.from(made(body.pieces), 'utf8');
}

function requestLine(url, options) {
  let line = 'GET ' + url.href + ' | accept: ' + (options.accept ?? 'text/html,text/plain;q=0.8');
  if (options.statusOnly) line += ' | status only';
  if (options.byteLimit) line += ' | at most ' + options.byteLimit + ' bytes';
  return line;
}

// What the old `fetchPublic` does, with the made-up web in place of the network.
export function webReader(old, routes, asked) {
  const { checkScope, pinnedAgent, LookupGate } = old;
  const lookup = async (host) => {
    const known = names[host] ?? [publicAddress];
    if (known === 'no answer') {
      clock.now += lookupWaitMs;
      const silent = new LookupGate(2, 1, () => new Promise(() => {}));
      return silent.lookup(host);
    }
    if (typeof known === 'string') {
      const code = nameFailures[known];
      throw Object.assign(new Error('getaddrinfo ' + code + ' ' + host), { code, syscall: 'getaddrinfo', hostname: host });
    }
    return known.map((address) => ({ address, family: address.includes(':') ? 6 : 4 }));
  };
  return async (url, domain, options = {}) => {
    asked.push(requestLine(url, options));
    checkScope(url, domain);
    const agent = await pinnedAgent(url, { lookup });
    await agent.close();
    options.signal?.throwIfAborted();
    const route = routes[url.href] ?? notFound;
    const delay = route.delayMs ?? 0;
    if (delay >= answerTimeoutMs) {
      clock.now += answerTimeoutMs;
      throw new DOMException('The operation was aborted due to timeout', 'TimeoutError');
    }
    clock.now += delay;
    if (route.failure) throw networkError(route.failure);
    const headers = new Headers(route.headers);
    if (options.statusOnly) return { status: route.status, body: '', headers };
    const bytes = bodyBytes(route.body);
    const limit = options.byteLimit ?? 2_000_000;
    for (let start = 0; start < bytes.length; start += chunkBytes) {
      const end = Math.min(start + chunkBytes, bytes.length);
      options.onBytes?.(end - start);
      if (end > limit) {
        if (options.byteLimit) throw new Error('Sitemap exceeds the XML byte limit.');
        throw new Error('Page exceeds the 2 MB collection limit.');
      }
    }
    return { status: route.status, body: bytes.toString('utf8'), headers };
  };
}

export async function withMovingClock(act) {
  const real = performance.now;
  clock.now = 0;
  performance.now = () => clock.now;
  try {
    return await act();
  } finally {
    performance.now = real;
  }
}

function webFile(routes) {
  const lines = Object.entries(routes).map(([address, route]) => JSON.stringify(address) + ': ' + JSON.stringify(route));
  const about = 'What each address answers; any other address answers "otherwise". A name in "names" has those addresses or '
    + 'fails that way; every other name has ' + publicAddress + '. The README says what "failure", "delayMs" and the forms of a body mean.';
  return '{\n"from": ' + JSON.stringify([checksFile, ...readerFiles]) + ',\n"about": ' + JSON.stringify(about)
    + ',\n"names": ' + JSON.stringify(names) + ',\n"otherwise": ' + JSON.stringify(notFound) + ',\n"routes": {\n' + lines.join(',\n') + '\n}\n}\n';
}

// Every finding code and every link outcome the old file names, so the generator knows when one is never reached.
function namedInOld(source) {
  const codes = [...source.matchAll(/code: '([a-z0-9-]+)'/g)].map((match) => match[1]);
  const outcomeType = source.match(/type Outcome = ([^;]+);/)[1];
  const outcomes = [...outcomeType.matchAll(/'([^']+)'/g)].map((match) => match[1]);
  return { codes: [...new Set(codes)], outcomes };
}

// The robots tool given a site address answers where the file came from and the report of its text
// (`apps/api/src/public-tools.service.ts:116-127`); the service cannot take a made-up web, so its three lines are here.
async function robotsOfSite(tools, answers, checks, reader, sent) {
  const serviceFile = 'apps/api/src/public-tools.service.ts';
  const robotsFile = 'apps/api/src/public-tools-robots.ts';
  const { robotsReport } = await tools.old(built(robotsFile));
  const run = (typed, options) => withMovingClock(async () => {
    const live = await checks.readRobotsTxt(checks.publicTarget(typed), reader);
    return { source: live.source, ...robotsReport({ text: live.text, ...options }) };
  });
  const entries = [
    ['the rules of a site with paths and crawlers', ['https://live.example/', { paths: ['/cart', '/shop'], crawlers: ['Slotbot'] }],
      (output) => output?.source === 'https://live.example/robots.txt' && output.matrix.length > 0],
    ['a site without a robots file', ['https://nomap.example/', { paths: ['/'] }], (output) => output?.source === 'https://nomap.example/robots.txt'],
    ['a robots file behind a redirect to another site', ['https://away.example/', {}], (output) => output?.source === 'https://cdn.example/robots/away.txt'],
    ['a page of HTML read as rules', ['https://html-robots.example/', {}], (output) => output?.issues.length > 0],
    ['a byte order mark and line ends of a site', ['https://bom-robots.example/', { paths: ['/café', '/caf%C3%A9'] }], (output) => output?.matrix.length > 0],
    ['a site that answers 500', ['https://server.example/', {}], fails('HTTP 500')],
  ];
  return namedCases(tools, 'pages-robots-site', [serviceFile, checksFile, robotsFile], run, entries, answers, sent);
}

export async function oldReader(tools) {
  return {
    checkScope: (await tools.old(built(readerFiles[0]))).checkScope,
    pinnedAgent: (await tools.old(built(readerFiles[1]))).pinnedAgent,
    LookupGate: (await tools.old(built(readerFiles[2]))).LookupGate,
  };
}

export default async function pages(tools, answers) {
  const checks = await tools.old(built(checksFile));
  const { publicTarget } = checks;
  const { parts, routes } = madeUpWeb();
  tools.file('page-web.json', webFile(routes));
  const asked = [];
  const reader = webReader(await oldReader(tools), routes, asked);
  const sent = () => {
    const list = [...asked].sort();
    asked.length = 0;
    return { asked: list };
  };
  const run = (check) => (typed, ...rest) => withMovingClock(() => check(publicTarget(typed), ...rest, reader));
  const from = [checksFile, 'page-web.json'];
  const typedOnly = (list) => list.map(([name, typed, shows]) => [name, [typed], shows]);
  const reached = { codes: new Set(), outcomes: new Set() };
  const noting = (shows) => (output, error) => {
    for (const code of codesOf(output)) reached.codes.add(code);
    for (const found of output?.links ?? []) reached.outcomes.add(found.outcome);
    return shows(output, error);
  };
  const counts = {};
  const write = async (name, check, entries) => {
    const noted = entries.map(([caseName, input, shows]) => [caseName, input, noting(shows)]);
    counts[name] = await namedCases(tools, name, from, run(check), noted, answers, sent);
  };
  await write('pages-outline', checks.pageOutline, typedOnly([...parts.outline.cases, ...parts.crawler.cases]));
  await write('pages-sitemaps', checks.sitemapUrls, typedOnly(parts.sitemaps.cases));
  await write('pages-canonical', checks.canonicalCheck, typedOnly(parts.canonical.cases));
  await write('pages-robots-file', checks.readRobotsTxt, typedOnly(parts.robotsFile.cases));
  await write('pages-broken-links', checks.brokenLinks, parts.links.cases);
  counts['pages-robots-site'] = await robotsOfSite(tools, answers, checks, reader, sent);
  const named = namedInOld(await readFile(tools.oldPath(checksFile), 'utf8'));
  const unreachedCodes = named.codes.filter((code) => !reached.codes.has(code));
  const unreachedOutcomes = named.outcomes.filter((outcome) => !reached.outcomes.has(outcome));
  const unreached = [...unreachedCodes, ...unreachedOutcomes];
  if (unreached.length > 0) throw new Error('No case of the made-up web reaches ' + unreached.join(', ') + '.');
  return { counts, codes: named.codes, outcomes: named.outcomes, routes: Object.keys(routes).length };
}
