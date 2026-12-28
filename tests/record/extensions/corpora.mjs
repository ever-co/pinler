// SPDX-License-Identifier: Apache-2.0
// Made-up corpora read by the old readers (T504): robots files, sitemap documents, HTML pages with broken markup, and
// answers with links and footnotes in several scripts. The inputs are invented here; every result is the old code's.
const files = 'packages/providers/dist/';
const domain = 'shop.example.test';
const origin = 'https://' + domain;

const asPlain = (value) => JSON.parse(JSON.stringify(value, (_name, member) => {
  if (member instanceof Map) return [...member];
  if (member instanceof Set) return [...member];
  if (member instanceof URL) return member.href;
  return member;
}));

async function outcome(act) {
  try {
    return { output: asPlain(await act()) };
  } catch (error) {
    const answer = { error: error.message };
    if (error.constructor !== Error) answer.type = error.constructor.name;
    return answer;
  }
}

// A case meant to show rows that shows none proves nothing, so the generator stops on it.
function mustShow(corpus, cases, names, rowsOf) {
  for (const name of names) {
    const found = cases.find((one) => one.what === name);
    if (!found) throw new Error(corpus + ': no case "' + name + '"');
    if (!rowsOf(found)) throw new Error(corpus + ': the case "' + name + '" shows no rows');
  }
}

const page = (body, type = 'text/html', status = 200, extra = {}) => ({ status, body, headers: new Headers({ 'content-type': type, ...extra }) });
const missing = () => ({ status: 404, body: '', headers: new Headers() });

// A made-up site: a map of path (with query) to answer; anything else is a small page.
function siteOf(paths) {
  return async (url) => {
    const answer = paths[url.pathname + url.search] ?? paths[url.pathname];
    if (typeof answer === 'function') return answer(url);
    if (answer) return answer;
    if (url.pathname === '/robots.txt') return missing();
    return page('<title>' + url.pathname + '</title>');
  };
}

const robotsFiles = [
  ['empty', ''],
  ['everything closed', 'User-agent: *\nDisallow: /'],
  ['closed for all, open for the product token', 'User-agent: *\nDisallow: /\n\nUser-agent: EverPinler\nAllow: /'],
  ['open for all, closed for the product token', 'User-agent: *\nAllow: /\n\nUser-agent: everpinler\nDisallow: /private'],
  ['longest rule wins', 'User-agent: *\nDisallow: /private\nAllow: /private/public'],
  ['wildcards and end anchor', 'User-agent: *\nDisallow: /*.pdf$\nDisallow: /*?session='],
  ['empty disallow', 'User-agent: *\nDisallow:'],
  ['crawl delay inside the budget', 'User-agent: *\nCrawl-delay: 3\nAllow: /'],
  ['crawl delay beyond the budget', 'User-agent: *\nCrawl-delay: 10'],
  ['crawl delay for the product token only', 'User-agent: EverPinler\nCrawl-delay: 6\n\nUser-agent: *\nCrawl-delay: 1'],
  ['byte order mark, CRLF, comments and unknown lines', '﻿User-agent: * # all\r\nDisallow: /private # closed\r\nNoindex: /x\r\nHost: shop.example.test\r\n'],
  ['keys in other cases', 'USER-AGENT: *\nDISALLOW: /Upper'],
  ['percent-encoded and accented paths', 'User-agent: *\nDisallow: /caf%C3%A9\nDisallow: /naïve'],
  ['several agents in one group', 'User-agent: other-bot\nUser-agent: EverPinler\nDisallow: /shared'],
  ['sitemap declarations', 'Sitemap: https://shop.example.test/a.xml\nsitemap: /relative.xml\nSitemap: https://other.example.test/b.xml\nUser-agent: *\nAllow: /'],
  ['rules before any agent', 'Disallow: /early\nUser-agent: *\nDisallow: /late'],
];
const robotsAnswers = [
  ['answered 404', missing()],
  ['answered 410', { status: 410, body: '', headers: new Headers() }],
  ['answered 500', { status: 500, body: 'Server error', headers: new Headers() }],
  ['answered 401', { status: 401, body: '', headers: new Headers() }],
  ['redirected inside the site', { status: 301, body: '', headers: new Headers({ location: '/robots-moved.txt' }) }],
  ['redirected to another site', { status: 302, body: '', headers: new Headers({ location: 'https://other.example.test/robots.txt' }) }],
  ['redirected without a destination', { status: 302, body: '', headers: new Headers() }],
];
const robotsPaths = ['/', '/private/x', '/private/public/y', '/doc.pdf', '/doc.pdf?x=1', '/list?session=1', '/caf%C3%A9', '/café',
  '/na%C3%AFve', '/Upper', '/upper', '/shared', '/early', '/late'];

export async function robots({ old }) {
  const { crawler } = await old(files + 'crawler.js');
  const cases = [];
  const check = async (what, robotsAnswer) => {
    const site = siteOf({ '/robots.txt': robotsAnswer, '/robots-moved.txt': page('User-agent: *\nDisallow: /private', 'text/plain') });
    const paths = {};
    for (const path of robotsPaths) {
      const found = await outcome(async () => (await crawler(domain, site).get(new URL(path, origin))).status);
      paths[path] = found.error ?? found.output;
    }
    const sitemaps = await outcome(() => crawler(domain, site).declaredSitemaps(origin));
    cases.push({ what, robots: robotsAnswer.body, status: robotsAnswer.status, paths, sitemaps });
  };
  for (const [what, text] of robotsFiles) await check(what, page(text, 'text/plain'));
  for (const [what, answer] of robotsAnswers) await check(what, answer);
  const refusesOne = (one) => Object.values(one.paths).some((status) => typeof status === 'string');
  mustShow('robots', cases, ['everything closed', 'open for all, closed for the product token', 'longest rule wins',
    'wildcards and end anchor', 'crawl delay beyond the budget', 'byte order mark, CRLF, comments and unknown lines',
    'keys in other cases', 'percent-encoded and accented paths', 'several agents in one group', 'answered 500',
    'redirected inside the site'], refusesOne);
  mustShow('robots', cases, ['empty', 'empty disallow', 'answered 404'], (one) => !refusesOne(one));
  mustShow('robots', cases, ['sitemap declarations'], (one) => one.sitemaps.output?.length > 0);
  return cases;
}

const urlset = (...locations) => '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">'
  + locations.map((loc) => '<url><loc>' + loc + '</loc></url>').join('') + '</urlset>';
const index = (...locations) => '<?xml version="1.0"?><sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">'
  + locations.map((loc) => '<sitemap><loc>' + loc + '</loc></sitemap>').join('') + '</sitemapindex>';
const xml = (body) => page(body, 'application/xml');
const many = (count, prefix) => Array.from({ length: count }, (_, at) => origin + prefix + (at + 1));

const sitemapSites = [
  ['one plain list', { '/sitemap.xml': xml(urlset(origin + '/a', origin + '/b', origin + '/c')) }],
  ['declared in robots', {
    '/robots.txt': page('Sitemap: ' + origin + '/declared.xml\nUser-agent: *\nAllow: /', 'text/plain'),
    '/declared.xml': xml(urlset(origin + '/declared-page')),
  }],
  ['robots closes a listed page', {
    '/robots.txt': page('User-agent: *\nDisallow: /closed', 'text/plain'),
    '/sitemap.xml': xml(urlset(origin + '/open', origin + '/closed')),
  }],
  ['entities, CDATA, spaces and a prefix', { '/sitemap.xml': xml('<?xml version="1.0"?><sm:urlset xmlns:sm="http://www.sitemaps.org/schemas/sitemap/0.9">'
    + '<sm:url><sm:loc> ' + origin + '/a?x=1&amp;y=2 </sm:loc></sm:url><sm:url><sm:loc><![CDATA[' + origin + '/cdata]]></sm:loc></sm:url></sm:urlset>') }],
  ['alternate languages', { '/sitemap.xml': xml('<?xml version="1.0"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">'
    + '<url><loc>' + origin + '/en</loc><xhtml:link rel="alternate" hreflang="fr" href="' + origin + '/fr"/><lastmod>2026-11-30</lastmod><priority>0.8</priority></url></urlset>') }],
  ['an index of two lists', {
    '/sitemap.xml': xml(index(origin + '/one.xml', origin + '/two.xml')),
    '/one.xml': xml(urlset(origin + '/one-a', origin + '/shared')),
    '/two.xml': xml(urlset(origin + '/two-a', origin + '/shared')),
  }],
  ['an index three levels deep', {
    '/sitemap.xml': xml(index(origin + '/level-1.xml')),
    '/level-1.xml': xml(index(origin + '/level-2.xml')),
    '/level-2.xml': xml(index(origin + '/level-3.xml')),
    '/level-3.xml': xml(urlset(origin + '/deep')),
  }],
  ['more documents than the limit', {
    '/sitemap.xml': xml(index(...many(10, '/part-').map((url) => url + '.xml'))),
    ...Object.fromEntries(Array.from({ length: 10 }, (_, at) => ['/part-' + (at + 1) + '.xml', xml(urlset(origin + '/from-part-' + (at + 1)))])),
  }],
  ['more entries than the limit', { '/sitemap.xml': xml(urlset(...many(150, '/entry-'))) }],
  ['locations the audit may not read', { '/sitemap.xml': xml(urlset(
    'https://other.example.test/x', '/relative', 'javascript:alert(1)', 'ftp://shop.example.test/file', origin + '/' + 'a'.repeat(2100),
    'https://user:secret@shop.example.test/login', 'https://sub.shop.example.test/sub', origin + '/kept')) }],
  ['broken XML', { '/sitemap.xml': xml('<?xml version="1.0"?><urlset><url><loc>' + origin + '/a</loc><url><loc>' + origin + '/b') }],
  ['an HTML page in place of the list', { '/sitemap.xml': page('<html><body><a href="/a">A</a></body></html>') }],
  ['an empty answer', { '/sitemap.xml': xml('') }],
  ['no list at all', {}],
  ['a list that answers 500', { '/sitemap.xml': { status: 500, body: '', headers: new Headers() } }],
  ['a text list', { '/sitemap.xml': page(origin + '/text-a\n' + origin + '/text-b\n', 'text/plain') }],
  ['a byte order mark and another encoding named', { '/sitemap.xml': xml('﻿<?xml version="1.0" encoding="ISO-8859-1"?>' + urlset(origin + '/café').replace(/^<\?xml[^>]*>/, '')) }],
  ['percent-encoded and Unicode locations', { '/sitemap.xml': xml(urlset(origin + '/caf%C3%A9', origin + '/東京', origin + '/a%20b', origin + '/a b')) }],
  ['a list of other sites only', { '/sitemap.xml': xml(urlset('https://other.example.test/a', 'https://another.example.test/b')) }],
];

export async function sitemaps({ old }) {
  const { crawler } = await old(files + 'crawler.js');
  const { discoverSitemaps, sitemapPages } = await old(files + 'sitemaps.js');
  const cases = [];
  for (const [what, paths] of sitemapSites) {
    const site = siteOf(paths);
    const start = new URL(origin + '/');
    const pages = await outcome(() => sitemapPages(domain, start, { fetchResource: site }));
    const discovered = await outcome(() => discoverSitemaps(start, undefined, domain, crawler(domain, site), 50));
    const documents = Object.fromEntries(Object.entries(paths).map(([path, answer]) => [path, { status: answer.status, body: answer.body }]));
    cases.push({ what, documents, sitemapPages: pages, discoverSitemaps: discovered });
  }
  mustShow('sitemaps', cases, ['one plain list', 'declared in robots', 'robots closes a listed page',
    'entities, CDATA, spaces and a prefix', 'alternate languages', 'an index of two lists', 'more documents than the limit',
    'more entries than the limit', 'locations the audit may not read', 'percent-encoded and Unicode locations'],
  (one) => one.sitemapPages.output?.pages.length > 0);
  return cases;
}

const brokenPages = [
  ['no title and no heading', '<html><body><p>Only text</p></body></html>'],
  ['unclosed tags and a missing head end', '<html><head><title>Unclosed<body><h1>Heading<p>One<p>Two<div><span>Three</html>'],
  ['two titles, one in the body', '<title>First</title><body><title>Second</title><h1>H</h1></body>'],
  ['several first-level headings', '<title>T</title><h1>One</h1><h1>Two</h1><h1></h1>'],
  ['robots meta in odd case and spacing', '<title>T</title><META NAME="Robots" CONTENT=" NoIndex , nofollow "><h1>H</h1>'],
  ['a relative and a foreign canonical', '<title>T</title><link rel="canonical" href="/other"><link rel="CANONICAL" href="https://other.example.test/x"><h1>H</h1>'],
  ['broken attribute quotes', '<title>T</title><a href="/a title=x>Link</a><img src=/i.png alt="unterminated><h1>H</h1>'],
  ['a script holding closing tags', '<title>T</title><script>document.write("</div></body>")</script><h1>H</h1>'],
  ['comments and CDATA holding tags', '<title>T</title><!-- <h1>Hidden</h1> --><![CDATA[<h1>Data</h1>]]><h1>Shown</h1>'],
  ['entities, including outside the basic plane', '<title>Caf&eacute; &amp; Tea &#x1F600; &#128512;</title><h1>&nbsp;Menu&nbsp;</h1>'],
  ['a title over sixty characters', '<title>' + 'Long title words '.repeat(8) + '</title><h1>H</h1>'],
  ['images without text', '<title>T</title><h1>H</h1><img src="/a.png"><img src="/b.png" alt=""><img src="/c.png" alt="  ">'],
  ['a base element', '<title>T</title><base href="https://other.example.test/"><a href="/x">X</a><h1>H</h1>'],
  ['broken structured data', '<title>T</title><script type="application/ld+json">{"@type": "Product", "name": </script><h1>H</h1>'],
  ['right-to-left and East Asian text', '<html lang="ar"><title>متجر</title><h1>東京の店</h1><h2>ما هي سياسة الإرجاع؟</h2><p>خلال أسبوع.</p></html>'],
  ['question headings without answers', '<title>T</title><h1>FAQ</h1><h2>How long is shipping?</h2><h2>Can I return it?</h2><p>Yes.</p>'],
  ['a frame set', '<title>T</title><frameset><frame src="/a"></frameset>'],
  ['only whitespace in the body', '<title>T</title><body>   \n\t  </body>'],
  ['a nul character and control characters', '<title>T\u0000itle\u0007</title><h1>H\u001b</h1>'],
  ['nested lists of links', '<title>T</title><h1>H</h1><ul><li><a href="/a">A<li><a href="/b">B</ul></a>'],
];

export async function pages({ old }) {
  const { pageAudit } = await old(files + 'audit.js');
  const context = { domain, market: 'US', language: 'en' };
  const cases = [];
  for (const [what, html] of brokenPages) {
    const result = await outcome(() => pageAudit.run('audit', { url: origin + '/page', html }, context));
    cases.push({ what, html, ...result });
  }
  mustShow('pages', cases, brokenPages.map(([what]) => what), (one) => one.output?.observations.length > 0);
  return cases;
}

// Annotated blocks: offsets of the first supplier count code points, those of the second count UTF-16 units.
const grin = '\u{1F600}';
const rare = '\u{20000}';
const guide = '[the guide](https://shop.example.test/guide)';

// The span of `part` in `text`, counted in code points or in UTF-16 units.
function spanOf(text, part, unit) {
  const at = text.indexOf(part);
  if (unit === 'utf16') return { start_index: at, end_index: at + part.length };
  const start = [...text.slice(0, at)].length;
  return { start_index: start, end_index: start + [...part].length };
}
const linked = (text, part, url, unit) => [{ text, annotations: [{ type: 'url_citation', url, ...spanOf(text, part, unit) }] }];

const annotatedCases = [
  ['code points before a link', 'xai', linked(grin + ' See ' + guide + ' now.', guide, 'https://shop.example.test/guide', 'points')],
  ['UTF-16 units read as code points', 'xai', linked(grin + ' See ' + guide + ' now.', guide, 'https://shop.example.test/guide', 'utf16')],
  ['a span over the link text only', 'xai', linked(grin + ' See ' + guide + ' now.', 'the guide', 'https://shop.example.test/guide', 'points')],
  ['a rare ideograph before a link', 'xai', linked(rare + rare + ' ' + guide, guide, 'https://shop.example.test/guide', 'points')],
  ['Cyrillic and a rare ideograph', 'xai', linked('Магазин ' + rare + ' [ссылка](https://shop.example.test/ru)', '[ссылка](https://shop.example.test/ru)',
    'https://shop.example.test/ru', 'points')],
  ['a link with no markdown around it', 'xai', [{ text: 'Plain text https://shop.example.test/plain end.', annotations: [
    { type: 'url_citation', url: 'https://shop.example.test/plain', start_index: 11, end_index: 42 }] }]],
  ['two blocks joined', 'xai', [
    { text: 'First [one](https://a.example.test/).', annotations: [{ type: 'url_citation', url: 'https://a.example.test/', start_index: 6, end_index: 36 }] },
    { text: grin + ' Second [two](https://b.example.test/).', annotations: [{ type: 'url_citation', url: 'https://b.example.test/', start_index: 9, end_index: 39 }] },
  ]],
  ['a block without annotations', 'xai', [{ text: 'No list here.', annotations: undefined }]],
  ['UTF-16 offsets in basic-plane text', 'data', [{ text: 'Shipping takes two days at Shop.', annotations: [
    { url: 'https://shop.example.test/shipping', title: 'Shipping', text: 'two days', start_index: 15, end_index: 23 }] }]],
  ['astral text with a matching quote', 'data', [{ text: grin + ' Shipping takes two days.', annotations: [
    { url: 'https://shop.example.test/shipping', text: 'two days', start_index: 18, end_index: 26 }] }]],
  ['astral text with a quote that does not match', 'data', [{ text: grin + ' Shipping takes two days.', annotations: [
    { url: 'https://shop.example.test/shipping', text: 'two days', start_index: 17, end_index: 25 }] }]],
  ['Arabic, Devanagari and Japanese spans', 'data', [{ text: 'الشحن سريع. शिपिंग तेज़। 配送は早い。', annotations: [
    { url: 'https://shop.example.test/ar', text: 'الشحن', start_index: 0, end_index: 5 },
    { url: 'https://shop.example.test/hi', start_index: 12, end_index: 19 },
    { url: 'https://shop.example.test/ja', start_index: 26, end_index: 31 }] }]],
  ['spans that start inside a pair or run past the end', 'data', [{ text: grin + 'abc', annotations: [
    { url: 'https://shop.example.test/a', start_index: 1, end_index: 3 }, { url: 'https://shop.example.test/b', start_index: 2, end_index: 9 },
    { url: 'javascript:alert(1)', start_index: 2, end_index: 4 }, { url: 'https://shop.example.test/c', start_index: 3, end_index: 3 }] }]],
];

const footnoteCases = [
  ['two numbered sources', 'Ships fast [[1]]. Returns are easy [[2]].', 2],
  ['a group and a number past the list', 'Both agree [[1, 2]] and a third [[3]].', 2],
  ['escaped, doubled and code markers', 'Escaped \\[[1]] and \\\\[[1]] and [[[1]]] and `[[1]]` and ```\n[[2]]\n```', 2],
  ['markers inside a link', 'See [the guide [[1]]](https://shop.example.test/) and [[2]].', 2],
  ['astral and right-to-left text before markers', grin + rare + ' الشحن [[1]] 東京 [[2]]', 2],
  ['a marker in an HTML paragraph', '<b>Bold</b> text [[1]]', 1],
  ['a long line around a marker', 'a'.repeat(300) + ' [[1]] ' + 'b'.repeat(200), 1],
  ['no markers', 'Plain answer.', 2],
];

const brandCases = [
  ['a brand in Latin with accents', 'Café Lumière', 'Try Café Lumière or cafe lumiere, see https://shop.example.test/ and [Shop](https://shop.example.test/a).'],
  ['a Japanese brand', '東京ショップ', 'おすすめは東京ショップです。'],
  ['a Cyrillic brand in another case', 'Магазин', 'магазин лучше.'],
  ['an Arabic brand', 'متجر', 'أفضل متجر هو متجرنا.'],
  ['a brand inside a longer word', 'Shop', 'Shopping and workshop are not the brand, but Shop is.'],
  ['an emoji next to the brand', 'Shop', grin + 'Shop' + grin + ' is open.'],
  ['no brand given', '', 'shop.example.test has the best prices.'],
];

export async function answers({ old }) {
  const citations = await old(files + 'citations.js');
  const { analyzeAnswer } = await old(files + 'answers.js');
  const context = { domain, market: 'US', language: 'en' };
  const cases = [];
  for (const [what, supplier, parts] of annotatedCases) {
    cases.push({ what, reader: 'joinAnnotatedAnswer', supplier, parts, ...(await outcome(() => citations.joinAnnotatedAnswer(parts, '\n', supplier))) });
  }
  for (const [what, answer, sourceCount] of footnoteCases) {
    cases.push({ what, reader: 'numberedSourcePassages', answer, sourceCount, ...(await outcome(() => citations.numberedSourcePassages(answer, sourceCount))) });
  }
  for (const [what, brand, answer] of brandCases) {
    const sample = { prompt: 'Which shop?', engine: 'g22-engine', method: 'model-api', answer, brand,
      citations: [{ url: 'https://shop.example.test/a', title: 'Shop' }, { url: 'https://other.example.test/b', title: 'Other' }],
      comparisonDomains: 'other.example.test' };
    cases.push({ what, reader: 'analyzeAnswer', sample, ...(await outcome(() => analyzeAnswer(context, sample))) });
  }
  const annotated = annotatedCases.filter(([, , parts]) => parts.some((part) => part.annotations?.length)).map(([what]) => what);
  mustShow('answers', cases, annotated, (one) => one.output?.citations?.length > 0);
  mustShow('answers', cases, ['two numbered sources', 'a group and a number past the list',
    'astral and right-to-left text before markers', 'a long line around a marker'], (one) => one.output?.sourcePassages.length > 0);
  mustShow('answers', cases, brandCases.map(([what]) => what), (one) => one.output?.observations.length > 0);
  return cases;
}

export async function all(tools) {
  return { robots: await robots(tools), sitemaps: await sitemaps(tools), pages: await pages(tools), answers: await answers(tools) };
}
