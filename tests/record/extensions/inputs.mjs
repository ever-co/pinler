// SPDX-License-Identifier: Apache-2.0
// Made-up inputs for every operation of the old providers: one that passes, then one field changed at a time to each
// value an old check treats differently (one below, at and one above each limit, empty, missing, another type).
//
// A long text is written as { "$repeat": "a", "count": 4001 } in the golden files; `expand` turns it into the text
// before the old function sees it, and the new test does the same. An input written as { "$json": "{...}" } is the
// body as the old API received it: the old code parses the text, so 5.0, 1e1 and -0 reach it as they were sent.
export const repeat = (text, count) => ({ $repeat: text, count });
const sent = (text) => ({ $json: text });

export function expand(value) {
  if (Array.isArray(value)) return value.map(expand);
  if (value === null || typeof value !== 'object') return value;
  if (typeof value.$repeat === 'string') return value.$repeat.repeat(value.count);
  if (typeof value.$json === 'string') return JSON.parse(value.$json);
  return Object.fromEntries(Object.entries(value).map(([name, member]) => [name, expand(member)]));
}

const missing = Symbol('missing');

// The base input with `field` set to each value; `missing` leaves the field out.
function each(base, field, values) {
  return values.map((value) => {
    const input = { ...base };
    if (value === missing) delete input[field];
    else input[field] = value;
    return { field, input };
  });
}

// Each text limit from both sides, also in signs of two bytes and in signs outside the basic plane, which are one
// code point and two UTF-16 units each, so the limit is met in units and in code points.
const texts = (limit) => [missing, '', '   ', 'a', repeat('a', limit), repeat('a', limit + 1), repeat('é', limit),
  repeat('é', limit + 1), repeat('\u{1F600}', limit / 2), repeat('\u{1F600}', limit / 2 + 1), repeat('\u{1F600}', limit),
  repeat('\u{1F600}', limit + 1), 7, null];

// A number as the body carried it, through the JSON text of the whole input.
const sentNumbers = (base, field, numbers) => numbers.map((number) => {
  const others = JSON.stringify(base).slice(1, -1);
  return { field, input: sent('{' + (others ? others + ',' : '') + JSON.stringify(field) + ':' + number + '}') };
});
const project = { domain: 'shop.example.test', market: 'US', language: 'en' };

const auditPages = [missing, 1, '20', ' 50 ', 50, 2, 49, 0, 51, -1, 3.5, '51', '1', '050', '+5', '5e1', '', ' ', {}, true,
  null, '٣'];

const marketBase = { keyword: 'inventory forecasting' };
const historyBase = { target: 'library.example.test', dateFrom: '2025-09-01', dateTo: '2025-10-31' };
const dates = [missing, '', '2025-07-31', '2025-08-01', '2025-08-02', '2026-12-09', '2026-12-10', '2026-12-11',
  '2025-13-01', '2025-02-30', '20250901', '2025-09-01T00:00:00Z'];
const platforms = [missing, '', 'google', 'chat_gpt', 'Google', 'bing'];
const locationCodes = [missing, 2840, '2840', 2826, '2826', 0, -1, 1.5, 'abc', '', null];
const hosts = [missing, '', 'library.example.test', 'WWW.Library.Example.Test', 'www.library.example.test',
  'https://library.example.test', 'not a host', 'a'.repeat(63) + '.test', 'a'.repeat(64), 'xn--bcher-kva.example', 7];

const gridBase = { keyword: 'coffee roaster', placeId: 'ChIJ-g22-place', latitude: 48.85, longitude: 2.35, gridSize: '1x1' };
const answerSurface = { prompt: 'Which roaster ships fastest?', engine: 'google_ai_mode' };

// [provider, operation, cases]; a case is { field, input } or { input } for the base.
export const planCases = [
  ['page-audit', 'audit', [{ input: {} }, ...each({}, 'maxPages', auditPages),
    ...sentNumbers({}, 'maxPages', ['50.0', '5e1', '51.0', '-0', '1.0', '0.0'])]],
  ['answer-evidence', 'answers', [{ input: {} }, { input: { prompt: '' } }]],
  ['dataforseo', 'market-sources', [{ input: marketBase }, ...each(marketBase, 'keyword', [...texts(250), 'a%b+c']),
    ...each(marketBase, 'platform', platforms), ...each(marketBase, 'locationCode', locationCodes),
    ...each({ ...marketBase, platform: 'chat_gpt' }, 'locationCode', [missing, 2840, '2840', 2826]),
    ...sentNumbers(marketBase, 'locationCode', ['2840.0', '2.84e3', '-0']),
    { field: 'two at once', input: { keyword: '', platform: 'bing' } }]],
  ['dataforseo', 'market-history', [{ input: historyBase }, ...each(historyBase, 'target', hosts),
    ...each(historyBase, 'dateFrom', dates), ...each(historyBase, 'dateTo', dates),
    { field: 'dateFrom', input: { ...historyBase, dateFrom: '2025-11-01', dateTo: '2025-10-31' } },
    { field: 'dateFrom', input: { ...historyBase, dateFrom: '2025-10-31', dateTo: '2025-10-31' } },
    ...each(historyBase, 'platform', platforms), ...each({ ...historyBase, platform: 'chat_gpt' }, 'locationCode', [2840, 2826]),
    { field: 'two at once', input: { ...historyBase, target: 'not a host', dateFrom: '' } }]],
  ...['keywords', 'rank', 'backlinks', 'links', 'domain', 'competitors', 'keyword-gap', 'link-gap', 'answers']
    .map((operation) => ['dataforseo', operation, [{ input: {} }, { input: { keyword: '' } }]]),
  ['serpapi', 'answers', [{ input: answerSurface }, ...each(answerSurface, 'engine',
    [missing, '', 'google_ai_mode', 'google_ai_overview', 'google', 7]), ...each(answerSurface, 'prompt', texts(700)),
    { field: 'two at once', input: { prompt: '', engine: 'google' } }]],
  ['serpapi', 'keywords', [{ input: {} }, { input: { keyword: '' } }]],
  ...['rank', 'videos', 'news', 'transcript'].map((operation) => ['serpapi', operation, [{ input: {} }]]),
  ['searchapi', 'answers', [{ input: { prompt: 'Which roaster ships fastest?' } }, ...each({ prompt: 'Which roaster ships fastest?' },
    'engine', [missing, '', 'google_ai_mode', 'chatgpt', 'gemini', 'bing', null, 7])]],
  ['searchapi', 'local-grid', [{ input: gridBase }, { input: { ...gridBase, gridSize: '3x3' } },
    ...each(gridBase, 'keyword', texts(700)), ...each(gridBase, 'placeId', [missing, '', 'a b', repeat('p', 512), repeat('p', 513)]),
    ...each(gridBase, 'latitude', [-84, 84, -84.01, 84.01, '48.85', missing]),
    ...each(gridBase, 'longitude', [-180, 180, -180.5, 180.5, '2.35', missing]),
    ...each(gridBase, 'gridSize', [missing, '2x2', '9', '']),
    ...each(gridBase, 'spacingMeters', [missing, 99, 100, 2000, 2001, 500.5, '500']),
    ...each(gridBase, 'zoom', [missing, 2, 3, 21, 22, 15.5, '15']),
    ...each(gridBase, 'placeId', ['caf\u00e9-g22']),
    ...sentNumbers(gridBase, 'zoom', ['15.0', '2.1e1', '-0']), ...sentNumbers(gridBase, 'spacingMeters', ['100.0', '1e2', '2e3']),
    ...sentNumbers(gridBase, 'latitude', ['-0', '84.0', '8.4e1', '84.000001']),
    { field: 'two at once', input: { ...gridBase, zoom: 30, keyword: '' } },
    { field: 'every field', input: {} }]],
  ['searchapi', 'keywords', [{ input: {} }]],
  ['searchapi', 'rank', [{ input: {} }]],
  ['prism-places', 'places', [{ input: { query: 'coffee', near: 'Lyon' } },
    ...each({ query: 'coffee', near: 'Lyon' }, 'query', texts(500)), ...each({ query: 'coffee', near: 'Lyon' }, 'near', texts(500)),
    ...each({ query: 'coffee', near: 'Lyon' }, 'limit', [missing, 1, 20, 0, 21, '5', '05', '5.0', ' 5', 2.5, -1, 'abc', null, '']),
    ...sentNumbers({ query: 'coffee', near: 'Lyon' }, 'limit', ['5.0', '2e1', '2.1e1', '-0', '1.0']),
    { field: 'two at once', input: { query: '', near: 'Lyon', limit: 0 } }]],
  ['prism-forums', 'discussions', [{ input: { query: 'coffee' } }, ...each({ query: 'coffee' }, 'query', texts(500)),
    ...each({ query: 'coffee' }, 'limit', [missing, 1, 20, 0, 21, '5', 2.5]), ...sentNumbers({ query: 'coffee' }, 'limit', ['5.0', '-0']),
    { field: 'two at once', input: { query: '', limit: 21 } }]],
  ...['brave-answers', 'exa-answer', 'grok-search', 'you-research'].map((id) => ['' + id, 'answers', [{ input: {} }]]),
  ['search-console', 'performance', [{ input: {} }]],
  ['google-analytics', 'traffic', [{ input: {} }]],
];

// Operations no provider has, and names every JavaScript object owns.
export const unknownOperations = [['serpapi', 'constructor'], ['serpapi', 'toString'], ['serpapi', '__proto__'],
  ['serpapi', 'hasOwnProperty'], ['serpapi', 'Answers'], ['serpapi', ''], ['g22-nobody', 'answers'], ['', 'audit']];

export const projects = [project, { domain: 'shop.example.test', market: 'GB', language: 'en' },
  { domain: 'shop.example.test', market: 'US', language: 'de' }, { domain: 'shop.example.test', market: 'Narnia', language: 'en' },
  { domain: 'shop.example.test', market: 'ZZ', language: 'en' }, { domain: 'shop.example.test', market: '', language: 'en' },
  { domain: 'https://www.shop.example.test', market: 'US', language: 'en' }];

export { project };
