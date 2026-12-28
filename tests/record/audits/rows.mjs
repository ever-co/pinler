// SPDX-License-Identifier: Apache-2.0
// The hand-made audit runs of T1001: each one stored as the old table keeps a run of provider `page-audit`, capability
// `audit`, with a name that says what it covers. Times are fixed; the generator gives each run an id from its name.
export const archiveDomain = 'archive.example';
const home = 'https://archive.example/';
const guide = home + 'guide';
const faq = home + 'faq';
const pricing = home + 'pricing';

const audit = (label, value, url = home, details = { method: 'http' }) => ({ kind: 'audit', label, value, url, details });
const pageTitle = (url = home, value = 'Archive') => audit('Page title', value, url);
const finding = (title, evidence) => ({ title, reason: 'Recorded page check.', evidence, priority: 'medium' });

function cover({ inspected = [home], attempts = [], reasons = [], remaining = 0, details = {} } = {}) {
  return { kind: 'audit-coverage', label: 'Discovered pages inspected', value: inspected.length,
    details: { inspectedUrls: inspected, attempts, reasons, remaining, ...details } };
}

function sitemap(value, pages = [], reasons = []) {
  return { kind: 'sitemap-coverage', label: 'Sitemap discovery coverage', value,
    details: { discoveredPages: pages.map((url) => ({ url })), reasons } };
}

const links = { url: home, maxPages: 5 };
const sitemaps = { url: home, discovery: 'sitemaps', maxPages: 5 };
let day = 0;
// Each run one hour after the one before, in the order of this list.
function at() {
  day += 1;
  return new Date(Date.UTC(2026, 4, 1, 8) + day * 3_600_000).toISOString();
}

function run(name, fields) {
  return { name, status: 'completed', input: links, series: 'archive', observations: [], recommendations: [],
    createdAt: at(), ...fields };
}

const coverageRuns = () => [
  run('queued audit', { status: 'queued', observations: [pageTitle(), cover()] }),
  run('running audit', { status: 'running' }),
  run('failed audit with recorded pages', { status: 'failed', observations: [pageTitle(), cover()] }),
  run('snapshot with one inspected page', { input: { url: home, html: '<h1>Archive</h1>' },
    observations: [pageTitle(), audit('Primary headings', 1)], recommendations: [finding('Review headings', [1])] }),
  run('snapshot without an inspected page', { input: { html: '<p>Archive</p>' },
    observations: [audit('Primary headings', 0)], recommendations: [finding('Add a heading', [0])] }),
  run('snapshot with two inspected pages', { input: { html: '<h1>Archive</h1>' },
    observations: [pageTitle(), pageTitle(guide, 'Guide')] }),
  run('links with recorded scope', { observations: [pageTitle(), pageTitle(guide, 'Guide'), cover({ inspected: [home, guide] })] }),
  run('sitemaps with a complete sitemap', { input: sitemaps,
    observations: [pageTitle(), cover(), sitemap('complete', [home])] }),
  run('sitemaps without sitemap coverage', { input: sitemaps, observations: [pageTitle(), cover()] }),
  run('sitemaps with another sitemap value', { input: sitemaps, observations: [pageTitle(), cover(), sitemap('reported', [home])] }),
  run('partial by a failed attempt', { observations: [pageTitle(),
    cover({ attempts: [{ requestedUrl: guide, outcome: 'blocked by robots.txt' }] })] }),
  run('partial by a reason', { observations: [pageTitle(), cover({ reasons: ['Page limit reached.'] })] }),
  run('partial by an empty reason alone', { observations: [pageTitle(), cover({ reasons: [''] })] }),
  run('partial by pages left over', { observations: [pageTitle(), cover({ remaining: 3 })] }),
  run('partial by a partial sitemap', { input: sitemaps, observations: [pageTitle(), cover(), sitemap('partial', [home, guide])] }),
  run('partial by an unavailable sitemap', { input: sitemaps, observations: [pageTitle(), cover(), sitemap('unavailable')] }),
  run('partial by a sitemap of a links audit', { observations: [pageTitle(), cover(), sitemap('partial')] }),
  run('remaining that is not a whole number', { observations: [pageTitle(), cover({ remaining: 1.5 })] }),
  run('remaining as text', { observations: [pageTitle(), cover({ remaining: '1' })] }),
  run('remaining below zero', { observations: [pageTitle(), cover({ remaining: -1 })] }),
  run('remaining above the safe whole numbers', { observations: [pageTitle(), cover({ remaining: 2 ** 53 })] }),
  run('remaining at the largest safe whole number', { observations: [pageTitle(), cover({ remaining: Number.MAX_SAFE_INTEGER })] }),
  run('coverage without its lists', { observations: [pageTitle(),
    { kind: 'audit-coverage', label: 'Discovered pages inspected', value: 1, details: { remaining: 0, reasons: [] } }] }),
  run('completed without any observation', {}),
  run('completed with only a collection error', { observations: [{ kind: 'collection-error', label: 'Page request failed',
    value: 'timeout', url: guide }] }),
];

const pageRuns = () => [
  run('attempts with final and asked addresses', { observations: [pageTitle(), cover({ inspected: [home], attempts: [
    { requestedUrl: guide, finalUrl: faq, outcome: 'inspected' },
    { requestedUrl: pricing, outcome: 'already inspected' },
    { requestedUrl: home + 'empty-final', finalUrl: '', outcome: 'inspected' },
    { finalUrl: 'ftp://archive.example/file', outcome: 'inspected' },
  ] })] }),
  run('an attempt that is no object', { observations: [pageTitle(), cover({ attempts: [null, 'https://archive.example/x'] })] }),
  run('inspected addresses in every form', { observations: [cover({ inspected: [42, 'not an address', 'ftp://archive.example/',
    'https://user:secret@archive.example/private', 'https://archive.example/#top', 'HTTPS://ARCHIVE.EXAMPLE:443/a b',
    'https://archive.example/%7euser', 'http://archive.example:80/', 'https://xn--bcher-kva.example/', 'https://bücher.example/',
    'https://archive.example/café?q=\u{1F600}', 'https://archive.example\t/tab', ' https://archive.example/padded '] })] }),
  run('observations that are no checks', { observations: [pageTitle(),
    { kind: 'sitemap-document', label: 'Sitemap document', value: 3, url: home + 'map.xml' },
    { kind: 'sitemap-coverage', label: 'Sitemap discovery coverage', value: 'complete', url: home, details: { discoveredPages: [] } },
    { kind: 'audit', label: 'Without address', value: 1 },
    { kind: 'audit', label: 'Address that is a number', value: 1, url: 7 },
    { kind: 'collection-error', label: 'Page request failed', value: 'timeout', url: guide },
    cover({ inspected: [home] })] }),
  run('page title marks a page as inspected', { observations: [pageTitle(guide, 'Guide'), audit('Page title', null, faq),
    audit('page title', 'lower case', pricing), cover({ inspected: [home] })] }),
  run('doubles among the reasons', { input: sitemaps, observations: [pageTitle(),
    cover({ reasons: ['Page limit reached.', 'Page limit reached.', 7, null, ''] }),
    sitemap('complete', [home], ['Page limit reached.', 'Sitemap index skipped.'])] }),
  run('sitemap pages in every form', { input: sitemaps, observations: [pageTitle(), cover(),
    { kind: 'sitemap-coverage', label: 'Sitemap discovery coverage', value: 'complete', details: { discoveredPages: [
      { url: guide }, { url: guide }, null, { url: 5 }, { url: 'ftp://archive.example/x' }, { location: faq }, { url: faq + '#part' },
    ], reasons: [] } }] }),
  run('sitemap pages that are no list', { input: sitemaps, observations: [pageTitle(), cover(),
    { kind: 'sitemap-coverage', label: 'Sitemap discovery coverage', value: 'complete', details: { discoveredPages: { url: guide } } }] }),
];

const findingRuns = () => [
  run('evidence over two pages', { observations: [pageTitle(), pageTitle(guide, 'Guide'), audit('Meta description', null),
    audit('Meta description', null, guide), cover({ inspected: [home, guide] })],
  recommendations: [finding('Add descriptions', [2, 3]), finding('Review the title', [0])] }),
  run('evidence that points nowhere', { observations: [pageTitle(), audit('Meta description', null),
    { kind: 'audit', label: 'No address', value: 1 }, cover()],
  recommendations: [finding('Out of range', [99]), finding('Below zero', [-1]), finding('Not whole', [1.5]),
    finding('Index as text', ['1']), finding('Without address', [2]), finding('One real, one missing', [1, 99]),
    finding('Repeated index', [1, 1]), finding('No evidence', [])] }),
  run('checks with a scope', { observations: [pageTitle(),
    audit('Structured data field', 'missing', home, { method: 'http', comparisonScope: 'json-ld:0' }),
    audit('Structured data field', 'missing', home, { method: 'http', comparisonScope: 'json-ld:1' }),
    audit('Structured data field', 'missing', home, { method: 'http', comparisonScope: 5 }), cover()],
  recommendations: [finding('Review the first item', [1]), finding('Review the second item', [2]),
    finding('Review a numbered scope', [3])] }),
  run('checks with a rule', { observations: [pageTitle(),
    audit('Rule check', 'issue', home, { method: 'http', rule: { id: 'heading-order', level: 2, tags: ['b', 'a'] } }),
    audit('Rule check', 'issue', home, { method: 'http', rule: 'heading-order' }),
    audit('Rule check', 'issue', home, { method: 'http', rule: null }),
    audit('Rule check', 'issue', home, { method: 'http', rule: 0 }),
    audit('Rule check', 'issue', home, { method: 'http', rule: false }), cover()],
  recommendations: [finding('Object rule', [1]), finding('Text rule', [2]), finding('Null rule', [3]), finding('Zero rule', [4]),
    finding('False rule', [5])] }),
  run('a check marked as not comparable', { observations: [pageTitle(),
    audit('Conditional check', 'issue', home, { method: 'http', comparable: false }),
    audit('Conditional check', 'issue', home, { method: 'http', comparable: 'no' }), cover()],
  recommendations: [finding('Not comparable', [1]), finding('Comparable as text', [2])] }),
  run('two recommendations with one key', { observations: [pageTitle(), audit('Primary headings', 0), pageTitle(guide, 'Guide'),
    audit('Primary headings', 0, guide), cover({ inspected: [home, guide] })],
  recommendations: [finding('Add a heading', [1]), finding('Add a heading', [1, 3]), finding('Add a heading', [3])] }),
  run('a finding key sorts its checks', { observations: [pageTitle(), audit('b', 1), audit('B', 1), audit('ä', 1),
    audit('\u{1F600}', 1), audit('Ａ', 1), audit('a', 1, home, { method: 'browser' }), cover()],
  recommendations: [finding('Sorted checks', [1, 2, 3, 4, 5, 6])] }),
  run('text outside the basic plane', { input: { url: home + '\u{1F600}/', maxPages: 5 },
    observations: [pageTitle(home + '\u{1F600}/', 'Archive \u{1F600}'), audit('\u{1D400} heading', '\u{1F600}', home + '\u{1F600}/'),
      cover({ inspected: [home + '\u{1F600}/'] })],
    recommendations: [finding('Review \u{1F600} \u{1D400}', [1])] }),
];

const scopeRuns = () => [
  run('a sitemap address alone makes sitemaps', { input: { url: home, sitemapUrl: home + 'map.xml', maxPages: 5 },
    observations: [pageTitle(), cover(), sitemap('complete', [home])] }),
  run('an empty start counts as none', { input: { url: '', maxPages: 5 }, observations: [pageTitle(), cover()] }),
  run('a start with a name and password', { input: { url: 'https://user:secret@archive.example/', maxPages: 5 } }),
  run('a limit as text with spaces', { inputText: '{"url": "https://archive.example/", "maxPages": " 5 "}' }),
  run('an empty limit', { inputText: '{"url": "https://archive.example/", "maxPages": ""}' }),
  run('no limit', { input: { url: home } }),
  run('a limit above fifty', { input: { url: home, maxPages: 51 } }),
  run('a limit in hexadecimal', { inputText: '{"url": "https://archive.example/", "maxPages": "0x10"}' }),
  run('a limit written with an exponent', { inputText: '{"url": "https://archive.example/", "maxPages": 1e1}' }),
  run('a limit written with a fraction', { inputText: '{"url": "https://archive.example/", "maxPages": 2.0}' }),
];

const oldPage = home + 'old';
const newPage = home + 'new';
const compared = { url: home, discovery: 'sitemaps', maxPages: 5 };

// Two audits of one scope whose comparison has every page state and every finding state with each of its reasons.
const comparisonRuns = () => [
  run('comparison baseline', { input: compared, series: 'compare', observations: [
    pageTitle(), audit('Meta description', null), audit('Primary headings', 0),
    audit('Conditional check', 'issue', home, { method: 'http', comparable: false }),
    pageTitle(guide, 'Guide'), audit('Meta description', null, guide), pageTitle(oldPage, 'Old'), audit('Word count', 10, oldPage),
    audit('Image alt text', 2), audit('Image alt text', 2, guide), cover({ inspected: [home, guide, oldPage] }),
    sitemap('complete', [home, guide, oldPage, faq]), audit('Robots meta', 'index'),
    audit('Structured data field', 'missing', home, { method: 'http', comparisonScope: 'json-ld:1' }),
  ], recommendations: [finding('Add a description', [1]), finding('Add a heading', [2]), finding('Review the condition', [3]),
    finding('Add a description', [5]), finding('Expand the page', [7]), finding('Add alt text', [8, 9]),
    finding('Review structured data', [13])] }),
  run('comparison current', { input: compared, series: 'compare', observations: [
    pageTitle(), audit('Meta description', 'Summary'), audit('Primary headings', 0), audit('Canonical link', null),
    audit('Robots meta', 'noindex'), pageTitle(newPage, 'New'), audit('Word count', 5, newPage),
    cover({ inspected: [home, newPage], attempts: [{ requestedUrl: guide, outcome: 'timed out' }] }),
    sitemap('complete', [home, guide, faq, newPage]),
    audit('Structured data field', 'missing', home, { method: 'http', comparisonScope: 'json-ld:0' }),
  ], recommendations: [finding('Add a heading', [2]), finding('Add a canonical link', [3]), finding('Remove noindex', [4]),
    finding('Expand the page', [6])] }),
];

export function archiveRuns() {
  day = 0;
  return [...coverageRuns(), ...pageRuns(), ...findingRuns(), ...scopeRuns(), ...comparisonRuns()];
}

// Pairs of the runs above, by name: baseline first.
export const archivePairs = [
  ['comparison baseline', 'comparison current'],
  ['comparison current', 'comparison baseline'],
  ['comparison baseline', 'comparison baseline'],
  ['links with recorded scope', 'partial by a failed attempt'],
  ['partial by a failed attempt', 'links with recorded scope'],
  ['snapshot with one inspected page', 'snapshot with two inspected pages'],
  ['evidence over two pages', 'two recommendations with one key'],
  ['two recommendations with one key', 'evidence over two pages'],
  ['checks with a scope', 'checks with a rule'],
  ['checks with a rule', 'checks with a rule'],
  ['a check marked as not comparable', 'checks with a rule'],
  ['a check marked as not comparable', 'a check marked as not comparable'],
  ['queued audit', 'links with recorded scope'],
  ['links with recorded scope', 'failed audit with recorded pages'],
  ['completed without any observation', 'completed with only a collection error'],
  ['completed with only a collection error', 'completed without any observation'],
  ['text outside the basic plane', 'text outside the basic plane'],
  ['links with recorded scope', 'text outside the basic plane'],
  ['inspected addresses in every form', 'attempts with final and asked addresses'],
  ['evidence that points nowhere', 'links with recorded scope'],
  ['evidence that points nowhere', 'evidence that points nowhere'],
  ['a finding key sorts its checks', 'a finding key sorts its checks'],
  ['page title marks a page as inspected', 'observations that are no checks'],
  ['sitemap pages in every form', 'sitemaps with a complete sitemap'],
];
