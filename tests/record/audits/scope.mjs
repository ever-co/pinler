// SPDX-License-Identifier: Apache-2.0
// The scope of an audit (proof of T1010, written here for lane K): the address normal form of the old `urlFor`, the
// recorded limit read from the input as PostgreSQL turns it into text, the whole scope, "same scope" and "recorded
// campaign scope", each by the old function over a run stored in the lane database.
import { idFor, insertProject, insertRun } from './old-app.mjs';

const built = (name) => 'apps/api/dist/' + name + '.js';

const handAddresses = [
  'https://example.org', 'https://example.org/', 'HTTPS://EXAMPLE.ORG/', 'https://EXAMPLE.org:443/#campaign', 'http://example.org:80/',
  'https://example.org:80/', 'http://example.org:443/', 'https://example.org:0443/', 'https://example.org:65535/',
  'https://example.org:65536/', 'https://example.org:-1/', 'https://example.org:/', 'https://example.org#', 'https://example.org/#',
  'https://example.org/?', 'https://example.org/?#', 'https://user@example.org/', 'https://user:secret@example.org/',
  'https://:secret@example.org/', 'https://@example.org/', 'https://:@example.org/', 'ftp://example.org/', 'file:///etc/hosts',
  'mailto:someone@example.org', 'javascript:alert(1)', 'data:text/plain,x', 'ws://example.org/', 'wss://example.org/',
  'https:example.org', 'https:/example.org', 'https:///example.org', 'https:\\\\example.org\\a\\b', '//example.org/', '/relative',
  'example.org', '', ' ', 'https://', 'https://.', 'https://example..org/', 'https://example.org./', 'https://-lead.example/',
  'https://bücher.example/', 'https://xn--bcher-kva.example/', 'https://BÜCHER.example/', 'https://münchen.test/',
  'https://例え.テスト/', 'https://ＥＸＡＭＰＬＥ.org/', 'https://example­.org/', 'https://\u{1F600}.example/',
  'https://xn--.example/', 'https://ﬀ.example/', 'https://exa mple.org/', 'https://ex%41mple.org/', 'https://ex%zzmple.org/',
  'https://127.0.0.1/', 'https://0x7f.1/', 'https://2130706433/', 'https://[::1]/', 'https://[2001:DB8::1]:8443/', 'https://[::1/',
  'https://example.org/a b', 'https://example.org/%7e', 'https://example.org/%7E', 'https://example.org/~user',
  'https://example.org/./a/../b', 'https://example.org/a/%2e%2e/b', 'https://example.org/café', 'https://example.org/\u{1F600}',
  'https://example.org/a\tb', 'https://example.org/a\nb', 'https://example.org/a\rb', '\thttps://example.org/', 'https://example.org/\t',
  ' https://example.org/ ', '\nhttps://example.org/\n', ' https://example.org/', 'https://example.org/%zz',
  'https://example.org//double', 'https://example.org/a?q=a b', 'https://example.org/a?q=é', "https://example.org/a?q='",
  'https://example.org/a#a b', 'https://example.org/a#é', 'https://example.org\\back', 'https://example.org/\u0000',
  'HtTpS://Example.Org/Path', 'https://example.org/path/', 'https://example.org/path',
  'https://example.org?query', 'https://example.org#fragment', 'https://user%40mail@example.org/', 'https://example.org:8080',
  'http://example.org:8080/', 'http://[::ffff:192.0.2.1]/', 'https://0.0.0.0/', 'https://256.256.256.256/', 'https://1.2.3/',
  'https://example.org/a%2Fb', 'https://example.org/%E2%82%AC', 'https://example.org/€', 'https://example.org/%e2%82%ac',
];

const parts = {
  scheme: ['https', 'http', 'HTTPS', 'HtTp', 'ftp', 'file', 'ws', 'mailto', ''],
  separator: ['://', '://', '://', ':/', ':', ':////', ':\\\\'],
  user: ['', '', '', 'user@', 'user:pass@', ':@', '@', 'us%40er@'],
  host: ['example.org', 'EXAMPLE.org', 'archive.example', 'bücher.example', 'xn--bcher-kva.example', 'ÄÖÜ.example', '例え.テスト',
    'münchen.test', '127.0.0.1', '[::1]', '[2001:db8::1]', 'example.org.', 'exa mple.org', 'ex%41mple.org', 'a..b.example', '',
    '\u{1F600}.example', 'ＥＸＡＭＰＬＥ.org', 'example­.org', '0x7f.1'],
  port: ['', '', '', ':', ':443', ':80', ':8080', ':0', ':65535', ':65536', ':0443', ':abc'],
  path: ['', '/', '/', '/a b', '/%7e', '/%7E', '/~user', '/./a/../b', '/a/%2e%2e/b', '/café', '/\u{1F600}', '/a\tb', '/a\nb',
    '/%zz', '//double', '\\back', '/guide/'],
  query: ['', '', '?', '?q=1', '?q=a b', '?q=é', "?'"],
  fragment: ['', '', '#', '#top', '#a b'],
  edge: ['', '', '', ' ', '\t', '\n', ' '],
};

// The hand list, then seeded combinations of the parts, without doubles, up to `count`.
export function addresses(seeded, count = 2000) {
  const random = seeded(1027);
  const seen = new Set(handAddresses);
  const list = [...seen];
  while (list.length < count) {
    const edge = random.pick(parts.edge);
    const address = edge + random.pick(parts.scheme) + random.pick(parts.separator) + random.pick(parts.user) +
      random.pick(parts.host) + random.pick(parts.port) + random.pick(parts.path) + random.pick(parts.query) +
      random.pick(parts.fragment) + random.pick(parts.edge);
    if (seen.has(address)) continue;
    seen.add(address);
    list.push(address);
  }
  return list;
}

// Values of `maxPages` as written into the input of a run. A missing key is the case `null` of `missing`.
export const limitTexts = ['0', '1', '2', '49', '50', '51', '-1', '-0', '1.5', '2.0', '50.0', '1e1', '1E1', '5e-1', '10e-1', '0.5e1',
  '1e400', '100', '1e2', '9007199254740993', '""', '" "', '" 5 "', '"5"', '"05"', '"0x10"', '"0X10"', '"0b11"', '"0o7"', '"1e1"',
  '"+5"', '"-5"', '"5."', '".5"', '"5,0"', '"٥"', '"Infinity"', '"5px"', '"\\t5\\n"', '"1_0"', '"50"', '"51"', '"null"',
  'true', 'false', 'null', '[]', '[5]', '{}', '{"value": 5}', 'missing'];

function inputWithLimit(text) {
  if (text === 'missing') return '{"url": "https://scope.example/"}';
  return '{"url": "https://scope.example/", "maxPages": ' + text + '}';
}

// Inputs of whole runs for the scope and the campaign scope: every field of the old selection, alone and together.
export const scopeInputs = [
  ['an empty input', '{}'], ['a start address', '{"url": "https://scope.example/start"}'], ['an empty start', '{"url": ""}'],
  ['a start of spaces', '{"url": "   "}'], ['a start that is a number', '{"url": 5}'], ['a start that is an object', '{"url": {"href": "x"}}'],
  ['a start with credentials', '{"url": "https://user:secret@scope.example/"}'], ['a start of another scheme', '{"url": "ftp://scope.example/"}'],
  ['a start with a fragment', '{"url": "https://SCOPE.example:443/a#b"}'], ['a start that does not parse', '{"url": "not an address"}'],
  ['page text', '{"html": "<h1>Scope</h1>"}'], ['page text and a limit', '{"html": "<h1>Scope</h1>", "maxPages": 9}'],
  ['empty page text', '{"html": ""}'], ['page text that is null', '{"html": null}'], ['page text that is a number', '{"html": 5}'],
  ['page text and a sitemap', '{"html": "<p>x</p>", "sitemapUrl": "https://scope.example/map.xml"}'],
  ['discovery links', '{"discovery": "links", "maxPages": 5}'], ['discovery sitemaps', '{"discovery": "sitemaps", "maxPages": 5}'],
  ['discovery in capitals', '{"discovery": "SITEMAPS", "maxPages": 5}'], ['an unknown discovery', '{"discovery": "unrecognized"}'],
  ['an empty discovery', '{"discovery": ""}'], ['discovery that is null', '{"discovery": null}'],
  ['discovery that is a number', '{"discovery": 1}'],
  ['links with a sitemap', '{"discovery": "links", "sitemapUrl": "https://scope.example/map.xml"}'],
  ['a sitemap alone', '{"sitemapUrl": "https://scope.example/map.xml"}'], ['an empty sitemap', '{"sitemapUrl": ""}'],
  ['a sitemap that does not parse', '{"sitemapUrl": "map.xml"}'], ['a sitemap that is null', '{"sitemapUrl": null}'],
  ['a sitemap that is a number', '{"sitemapUrl": 5}'], ['a sitemap with a fragment', '{"sitemapUrl": "https://scope.example/map.xml#x"}'],
  ['a limit as a number', '{"maxPages": 5}'], ['a limit as text', '{"maxPages": "5"}'], ['a limit that is true', '{"maxPages": true}'],
  ['a limit that is a list', '{"maxPages": [5]}'], ['a limit of zero', '{"maxPages": 0}'], ['a limit of fifty-one', '{"maxPages": 51}'],
  ['everything for sitemaps', '{"url": "https://scope.example/", "discovery": "sitemaps", "sitemapUrl": "https://scope.example/map.xml", "maxPages": 50}'],
  ['an input that is a list', '[1, 2]'], ['an input that is text', '"https://scope.example/"'], ['an input that is null', 'null'],
];

export const scopeDomains = ['scope.example', 'SCOPE.example', 'bücher.example', '', 'exa mple.example', 'scope.example:8443'];

async function scopeParts(tools, session) {
  const history = await tools.old(built('audit-history'), ['urlFor']);
  const campaign = await tools.old(built('audit-campaign'));
  const service = await tools.old(built('audit-campaign.service'), ['selectors']);
  const { runs } = await tools.old(built('schema'));
  const { ResearchDatabase } = await tools.old(built('database'));
  const { projectAudits } = await tools.old(built('audit-history.service'));
  const db = session.app.get(ResearchDatabase).db;
  return { ...history, ...campaign, selectors: service.selectors, runs, db, projectAudits };
}

// Stores one run per input in a project per domain and reads them back with the old campaign selection.
async function selectedRows(session, old, cases, label) {
  const projects = new Map();
  const rows = [];
  for (const [index, item] of cases.entries()) {
    if (!projects.has(item.domain)) {
      const id = idFor('scope', 'project ' + item.domain);
      await insertProject(session.raw, { id, tenant: 'alpha', name: 'Scope', domain: item.domain });
      projects.set(item.domain, id);
    }
    const id = idFor('scope', label + ' run ' + index);
    const createdAt = new Date(Date.UTC(2026, 0, 1) + index * 1000).toISOString();
    await insertRun(session.raw, { id, projectId: projects.get(item.domain), inputText: item.inputText,
      series: item.series ?? 'scope', createdAt });
    rows.push(id);
  }
  const stored = new Map();
  for (const projectId of projects.values()) {
    for (const row of await old.db.select(old.selectors).from(old.runs).where(old.projectAudits(projectId))) stored.set(row.id, row);
  }
  return rows.map((id) => stored.get(id));
}

const selectedFields = ({ snapshot, start, discovery, sitemapUrl, limit, validTypes, series }) =>
  ({ snapshot, start, discovery, sitemapUrl, limit, validTypes, series });

function file(from, lines) {
  return '{\n"from": ' + JSON.stringify(from) + ',\n"cases": [\n' + lines.join(',\n') + '\n]\n}\n';
}

function scopeCases() {
  const cases = [];
  for (const domain of scopeDomains) {
    for (const [name, inputText] of scopeInputs) cases.push({ name, inputText, domain });
  }
  for (const text of limitTexts) cases.push({ name: 'limit ' + text, inputText: inputWithLimit(text), domain: 'scope.example' });
  for (const series of ['', ' ', '\t', 'recorded', ' recorded ']) {
    cases.push({ name: 'series ' + JSON.stringify(series), inputText: '{"url": "https://scope.example/"}', domain: 'scope.example', series });
  }
  return cases;
}

// Pairs for "same scope": inputs that differ in one way each, and series that are equal, empty or different.
const samePairs = [
  ['{"url": "https://scope.example/"}', '{"url": "https://SCOPE.example:443/#x"}'],
  ['{"url": "https://scope.example/"}', '{}'], ['{"url": ""}', '{}'], ['{"discovery": "links"}', '{}'],
  ['{"discovery": "links"}', '{"discovery": "unrecognized"}'], ['{"maxPages": 5}', '{"maxPages": "5"}'],
  ['{"maxPages": 5}', '{"maxPages": " 5 "}'], ['{"maxPages": 5}', '{"maxPages": 5.0}'], ['{"maxPages": 1}', '{}'],
  ['{"maxPages": 0}', '{"maxPages": 51}'], ['{"maxPages": ""}', '{"maxPages": 0}'], ['{"html": "<p>a</p>"}', '{"html": "<p>b</p>"}'],
  ['{"html": "<p>a</p>"}', '{"maxPages": 1}'], ['{"sitemapUrl": "https://scope.example/map.xml"}', '{"discovery": "sitemaps"}'],
  ['{"sitemapUrl": "https://scope.example/map.xml#a"}', '{"sitemapUrl": "https://scope.example/map.xml"}'],
  ['{"sitemapUrl": "map.xml"}', '{"sitemapUrl": "other.xml"}'], ['{"url": "ftp://a.example/"}', '{"url": "ftp://b.example/"}'],
];

async function samePairCases(session, old) {
  const cases = [];
  for (const [first, second] of samePairs) {
    for (const [baselineSeries, currentSeries] of [['s', 's'], ['', ''], ['s', 't'], [' ', ' ']]) {
      cases.push({ first, second, baselineSeries, currentSeries });
    }
  }
  const stored = await selectedRows(session, old, cases.flatMap((item) => [
    { inputText: item.first, domain: 'same.example', series: item.baselineSeries },
    { inputText: item.second, domain: 'same.example', series: item.currentSeries }]), 'same');
  return cases.map((item, index) => {
    const baseline = stored[index * 2];
    const current = stored[index * 2 + 1];
    const input = [{ baseline: { inputText: item.first, series: item.baselineSeries },
      current: { inputText: item.second, series: item.currentSeries }, domain: 'same.example' }];
    return JSON.stringify({ input, output: old.hasMatchingAuditScope(baseline, current, 'same.example') });
  });
}

export async function scopeFiles(tools, session) {
  const old = await scopeParts(tools, session);
  const list = addresses(tools.seeded);
  const addressLines = list.map((address) => JSON.stringify({ input: [address], output: old.urlFor(address) }));
  tools.file('scope-addresses.json', file(['apps/api/src/audit-history.ts:32-42'], addressLines));
  const cases = scopeCases();
  const rows = await selectedRows(session, old, cases, 'inputs');
  const scopeLines = cases.map((item, index) => {
    const row = rows[index];
    const output = { selected: selectedFields(row), scope: old.auditScope(row, item.domain),
      recordedCampaignScope: old.hasRecordedCampaignScope(row, item.domain) };
    const input = [{ name: item.name, inputText: item.inputText, series: item.series ?? 'scope', domain: item.domain }];
    return JSON.stringify({ input, output });
  });
  tools.file('scope-inputs.json', file(['apps/api/src/audit-history.service.ts:9-18', 'apps/api/src/audit-campaign.service.ts:10-18',
    'apps/api/src/audit-history.ts:44-55', 'apps/api/src/audit-campaign.ts:6-13'], scopeLines));
  const sameLines = await samePairCases(session, old);
  tools.file('scope-same.json', file(['apps/api/src/audit-history.ts:57-63'], sameLines));
  return { 'scope-addresses': addressLines.length, 'scope-inputs': scopeLines.length, 'scope-same': sameLines.length };
}
