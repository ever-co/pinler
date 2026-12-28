// SPDX-License-Identifier: Apache-2.0
// The rules of the research core that need no database: series of equal settings, canonical JSON, paging, date windows,
// shares, authority change, the site of a target, fixed ids and the first due time of a schedule.
import { namedCases } from './cases.mjs';

const api = (name) => 'apps/api/src/' + name + '.ts';
const built = (name) => 'apps/api/dist/' + name + '.js';
const moment = '2026-06-15T12:00:00.000Z';

const project = { domain: 'example.com', market: 'US', language: 'en' };

function seriesInputs() {
  const run = (input, providerId = 'serpapi', capability = 'answers') => ({ providerId, capability, input });
  return [
    ['plain input', project, run({ prompt: 'Who sells tea?' }), []],
    ['keys in another order give the same series', project, run({ engine: 'engine-g', prompt: 'Who sells tea?' }), []],
    ['keys in another order give the same series, other side', project, run({ prompt: 'Who sells tea?', engine: 'engine-g' }), []],
    ['nested keys are sorted too', project, run({ filters: { b: 1, a: 2 }, prompt: 'x' }), []],
    ['nested keys are sorted too, other side', project, run({ prompt: 'x', filters: { a: 2, b: 1 } }), []],
    ['lists keep their order', project, run({ prompts: ['a', 'b'] }), []],
    ['lists keep their order, reversed', project, run({ prompts: ['b', 'a'] }), []],
    ['empty input', project, run({}), []],
    ['a sample field is left out and marks the series', project, run({ prompt: 'x', html: '<p>saved</p>' }, 'page-audit', 'evaluate'), ['html']],
    ['another sample text gives the same series', project, run({ prompt: 'x', html: '<p>changed</p>' }, 'page-audit', 'evaluate'), ['html']],
    ['without the sample field the series differs', project, run({ prompt: 'x' }, 'page-audit', 'evaluate'), ['html']],
    ['a sample field that is empty still marks the series', project, run({ prompt: 'x', html: '' }, 'page-audit', 'evaluate'), ['html']],
    ['a sample field set to null still marks the series', project, run({ prompt: 'x', html: null }, 'page-audit', 'evaluate'), ['html']],
    ['two sample fields', project, run({ prompt: 'x', html: 'a', text: 'b' }, 'page-audit', 'evaluate'), ['html', 'text']],
    ['a sample field that is not in the input', project, run({ prompt: 'x' }, 'page-audit', 'evaluate'), ['html', 'text']],
    ['another domain', { ...project, domain: 'example.org' }, run({ prompt: 'Who sells tea?' }), []],
    ['another market', { ...project, market: 'GB' }, run({ prompt: 'Who sells tea?' }), []],
    ['another language', { ...project, language: 'de' }, run({ prompt: 'Who sells tea?' }), []],
    ['another supplier', project, run({ prompt: 'Who sells tea?' }, 'dataforseo'), []],
    ['another operation', project, run({ prompt: 'Who sells tea?' }, 'serpapi', 'organic'), []],
    ['a number and its text differ', project, run({ depth: 10 }), []],
    ['a number and its text differ, text', project, run({ depth: '10' }), []],
    ['the number 3 once more, 3.0 as written is in series-written', project, run({ depth: 3.0 }), []],
    ['3 as a whole number', project, run({ depth: 3 }), []],
    ['the number 1000, 1e3 as written is in series-written', project, run({ depth: 1e3 }), []],
    ['names that are whole numbers come first', project, run({ b: 1, 10: 'ten', 2: 'two', a: 0 }), []],
    ['text outside the basic plane', project, run({ prompt: 'Tee 🍵 und Kaffee, 東京' }), []],
    ['non-Latin names are sorted by code units', project, run({ 'é': 1, 'z': 2, 'É': 3, '😀': 4, 'ﬀ': 5 }), []],
    ['a long prompt', project, run({ prompt: 'long '.repeat(400) }), []],
  ];
}

function stableJsonInputs() {
  return [
    ['an object', { b: 1, a: 2 }],
    ['a list keeps its order', [3, 1, 2]],
    ['objects inside lists are sorted', [{ b: 1, a: { d: 1, c: 2 } }]],
    ['whole-number names first in number order', { b: 1, 10: 2, 2: 3, a: 4, '-1': 5, '01': 6, '1.5': 7 }],
    ['upper case before lower case', { b: 1, B: 2, a: 3, A: 4 }],
    ['names outside ASCII by code units', { 'é': 1, 'e': 2, 'f': 3, '😀': 4, 'ﬀ': 5, '\u{10000}': 6 }],
    ['numbers', { whole: 3.0, fraction: 2.5, large: 1e21, small: 1e-7, negative: -0, exponent: 1e3 }],
    ['texts that need escapes', { text: 'line\nbreak "quoted" \\ \u0001  ' }],
    ['null and booleans', { n: null, t: true, f: false }],
    ['empty object and list', { o: {}, l: [] }],
    ['a plain text', 'text'],
    ['a number', 42],
    ['null', null],
  ];
}

// Request bodies as the old route got them, as text. The route reads them with JSON.parse before it makes the series, so a
// number keeps no trace of how it was written; a port that hashes 3.0 as "3.0" splits the series.
function writtenSeriesInputs() {
  const body = (input) => '{"providerId":"serpapi","capability":"answers","input":' + input + '}';
  const depth = (written) => ['depth written ' + written, project, body('{"depth":' + written + '}'), []];
  const numbers = ['3', '3.0', '3.00', '1000', '1e3', '1E3', '10e2', '1000.0', '0', '-0', '-0.0', '2.5', '2.50', '0.1', '1e-7', '1e21',
    '100000000000000000000', '9007199254740992', '9007199254740993', '1e400', '"3.0"'];
  return [
    ...numbers.map(depth),
    ['spaces and line breaks in the body', project, ' {\n "providerId" : "serpapi",\t"capability":"answers", "input": { "depth": 3 } }\n', []],
    ['a name twice: the last value counts', project, body('{"depth":1,"depth":3}'), []],
    ['an escaped letter', project, body('{"prompt":"T\\u00e9e"}'), []],
    ['the same letter unescaped', project, body('{"prompt":"Tée"}'), []],
    ['the letter as e and a combining accent', project, body('{"prompt":"Te\\u0301e"}'), []],
    ['a sample field written as 3.0', project, '{"providerId":"page-audit","capability":"evaluate","input":{"prompt":"x","html":3.0}}', ['html']],
  ];
}

function writtenStableJsonInputs() {
  return [
    ['numbers as a supplier writes them', '{"whole":3.0,"fraction":2.50,"large":1e21,"small":1e-7,"negative":-0,"exponent":1e3}'],
    ...['3.0', '-0', '-0.0', '1E3', '0.1', '100000000000000000000', '9007199254740993', '1e400', '-1e400', '5e-324', '2e-324']
      .map((written) => ['the number written ' + written, written]),
    ['a name twice: the last value counts', '{"a":1,"a":2}'],
    ['an escaped letter', '"T\\u00e9e"'],
    ['half of a pair, escaped', '"\\ud83d"'],
    ['a name that is the prototype of objects', '{"__proto__":1,"a":2}'],
    ['spaces around and between', ' { "b" : 1 ,\n "a" : [ 2 , 1 ] } '],
  ];
}

// A value the request did not carry is written as null in the input of a case.
const shown = (value) => (value === undefined ? 'missing' : JSON.stringify(value));

const pageValues = [
  undefined, '', '0', '1', '2', '49', '50', '199', '200', '201', '-1', '+1', '1.0', '1e3', ' 1', '1 ', '01', '0001',
  '2147483646', '2147483647', '2147483648', '9007199254740991', '9007199254740992', '99999999999999999999', 'abc', '٣', '１',
  '0x10', 'NaN', 'Infinity',
];

function pageInputs() {
  const cases = [];
  for (const value of pageValues) cases.push(['limit ' + shown(value), value, undefined]);
  for (const value of pageValues) cases.push(['offset ' + shown(value), undefined, value]);
  cases.push(['both wrong: the limit is checked first', 'x', '-1']);
  cases.push(['limit out of range, offset not a number: the limit is checked first', '201', 'x']);
  cases.push(['limit fine, offset out of range', '10', '2147483648']);
  return cases;
}

const days = ['2026-01-01', '2026-12-31', '2024-02-29', '2026-02-29', '2026-02-28', '2025-12-31', '0000-01-01', '0001-01-01',
  '9999-12-31', '1970-01-01', '1969-12-31', '2026-13-01', '2026-00-10', '2026-04-31', '2026-1-01', '2026-01-1', '26-01-01',
  '+002026-01-01', '2026-01-01T00:00:00Z', ' 2026-01-01', '2026/01/01', '２０２６-01-01', '', 'today', null, undefined, 20260101];

function windowInputs() {
  const cases = [];
  for (const day of days) cases.push(['one day ' + shown(day), day, day]);
  const pairs = [
    ['one day', '2026-03-01', '2026-03-01'],
    ['two days', '2026-03-01', '2026-03-02'],
    ['the last day before the first', '2026-03-02', '2026-03-01'],
    ['364 days apart: 365 days', '2026-01-01', '2026-12-31'],
    ['365 days apart: 366 days', '2026-01-01', '2027-01-01'],
    ['a leap year, 365 days apart', '2024-01-01', '2024-12-30'],
    ['a leap year, 366 days apart', '2024-01-01', '2024-12-31'],
    ['the first day wrong and the window too long: the day is checked first', '2026-02-30', '2030-01-01'],
    ['the last day wrong', '2026-03-01', '2026-02-30'],
    ['across the turn of the year', '2025-12-31', '2026-01-01'],
    ['the earliest day', '0001-01-01', '0001-01-02'],
    ['the latest day', '9999-12-30', '9999-12-31'],
  ];
  return [...cases, ...pairs];
}

function metric(positive, known) {
  return { positive, known, unknown: 0 };
}

function shareInputs() {
  return [
    ['no known sample before', metric(0, 0), metric(1, 2)],
    ['no known sample after', metric(1, 2), metric(0, 0)],
    ['from none to all', metric(0, 4), metric(4, 4)],
    ['from all to none', metric(4, 4), metric(0, 4)],
    ['equal shares', metric(1, 2), metric(2, 4)],
    ['one third to two thirds', metric(1, 3), metric(2, 3)],
    ['two thirds to one third', metric(2, 3), metric(1, 3)],
    ['half up above zero', metric(0, 8), metric(1, 800)],
    ['half up below zero', metric(1, 800), metric(0, 8)],
    ['exactly half a hundredth up', metric(0, 1), metric(1, 20000)],
    ['exactly half a hundredth down', metric(1, 20000), metric(0, 1)],
    ['one seventh', metric(0, 7), metric(1, 7)],
    ['minus one seventh', metric(1, 7), metric(0, 7)],
    ['large counts', metric(999999, 1000000), metric(1, 1000000)],
  ];
}

function selectors(overrides = {}) {
  return { providerId: 'serpapi', series: 'a'.repeat(64), prompt: 'Who sells tea?', engine: 'Engine G',
    method: 'search-surface', model: 'model-a', market: 'US', language: 'en', ...overrides };
}

function stats(positive, known) {
  return { samples: known, returned: known, noAnswer: 0, mention: metric(positive, known), citation: metric(known - positive, known),
    firstSampleAt: '2026-03-01T00:00:00.000Z', lastSampleAt: '2026-03-02T00:00:00.000Z', evidence: [] };
}

function groupInputs() {
  const both = { baseline: stats(1, 4), current: stats(3, 4) };
  return [
    ['both periods: comparable', { selectors: selectors(), periods: both }],
    ['only the current period', { selectors: selectors(), periods: { current: stats(1, 2) } }],
    ['only the baseline', { selectors: selectors(), periods: { baseline: stats(1, 2) } }],
    ['a missing model: unknown context', { selectors: selectors({ model: null }), periods: both }],
    ['a missing prompt: unknown context', { selectors: selectors({ prompt: null }), periods: both }],
    ['a missing market and only one period: unknown context wins', { selectors: selectors({ market: null }), periods: { current: stats(1, 2) } }],
    ['every selector missing', { selectors: selectors({ prompt: null, engine: null, method: null, model: null, market: null, language: null }), periods: both }],
    ['no known sample on one side', { selectors: selectors(), periods: { baseline: stats(0, 0), current: stats(1, 2) } }],
  ];
}

const domains = ['example.com', 'www.example.com', 'WWW.Example.COM', 'https://www.example.com/path', 'http://example.com:8080/',
  'example.com:8080', 'user:pass@example.com', 'https://user@example.com/', 'example.com.', 'www.example.com.', 'blog.example.com',
  'xn--exmple-cua.example', 'exämple.example', '例え.test', '127.0.0.1', '[::1]', 'www.test', 'www', '', ' ', 'not a site', 'https://',
  'ftp://example.com', 'example.com/path?q=1#top', 'EXAMPLE.com.', 'www.www.example.com'];

const targets = [...domains, undefined, null, 42, '  example.com  ', 'Example.com/Page', 'www.Example.com/a', 'https://WWW.example.com:443/'];

function authorityReading(id, observations, completedAt) {
  return { id, providerId: 'dataforseo', observations, completedAt: completedAt && new Date(completedAt),
    createdAt: new Date('2026-05-01T08:00:00.000Z') };
}

function linkMetric(target, metric, value, scale) {
  const details = { scope: 'backlink-index', target, metric, ...(scale === undefined ? {} : { scale }) };
  return { kind: 'link-metric', label: metric, value, details };
}

function readingInputs() {
  const site = 'example.com';
  const run = (observations, completedAt = '2026-05-02T09:30:00.000Z') => authorityReading('run-1', observations, completedAt);
  return [
    ['rank on a scale, referring domains', run([linkMetric(site, 'rank', 412, [0, 1000]), linkMetric(site, 'referring_domains', 87)]), site],
    ['a rank without a scale is not reported', run([linkMetric(site, 'rank', 412), linkMetric(site, 'referring_domains', 87)]), site],
    ['a scale of one number', run([linkMetric(site, 'rank', 412, [1000])]), site],
    ['a scale of three numbers', run([linkMetric(site, 'rank', 412, [0, 1000, 5])]), site],
    ['a scale written as text', run([linkMetric(site, 'rank', 412, ['0', '1000'])]), site],
    ['a scale upside down is still a scale', run([linkMetric(site, 'rank', 412, [1000, 0])]), site],
    ['a rank as text', run([linkMetric(site, 'rank', '412', [0, 1000])]), site],
    ['a rank of zero', run([linkMetric(site, 'rank', 0, [0, 100])]), site],
    ['a fraction', run([linkMetric(site, 'rank', 41.5, [0, 100])]), site],
    ['another site is not read', run([linkMetric('other.example', 'rank', 50, [0, 100])]), site],
    ['the site with www is another target', run([linkMetric('www.example.com', 'rank', 50, [0, 100])]), site],
    ['the first matching finding counts', run([linkMetric(site, 'rank', 10, [0, 100]), linkMetric(site, 'rank', 20, [0, 100])]), site],
    ['referring domains as text', run([linkMetric(site, 'referring_domains', '87')]), site],
    ['without an end time the creation counts', run([linkMetric(site, 'rank', 5, [0, 10])], null), site],
    ['no finding at all', run([]), site],
  ];
}

function changeInputs() {
  const reading = (rank, rankScale, referringDomains) => ({ runId: 'r', providerId: 'p', measuredAt: '2026-05-01T00:00:00.000Z',
    rank, rankScale, referringDomains });
  return [
    ['both numbers change', reading(50, [0, 100], 120), reading(40, [0, 100], 100)],
    ['a fall carries its sign', reading(30, [0, 100], 80), reading(40, [0, 100], 100)],
    ['no change is zero', reading(40, [0, 100], 100), reading(40, [0, 100], 100)],
    ['another scale gives no rank change', reading(50, [0, 1000], 120), reading(40, [0, 100], 100)],
    ['the same width elsewhere is another scale', reading(50, [1, 101], 120), reading(40, [0, 100], 100)],
    ['no rank before', reading(50, [0, 100], 120), reading(null, null, 100)],
    ['no referring domains now', reading(50, [0, 100], null), reading(40, [0, 100], 100)],
    ['fractions', reading(50.5, [0, 100], 1), reading(40.25, [0, 100], 0.5)],
  ];
}

function watchIdInputs() {
  const projectId = '7d3c2b1a-0f9e-4d8c-b7a6-5e4f3d2c1b0a';
  return [
    ['a keyword watch', projectId, 'rank:serpapi:desktop:tea shop'],
    ['the same name gives the same id', projectId, 'rank:serpapi:desktop:tea shop'],
    ['another project', '00000000-0000-4000-8000-000000000001', 'rank:serpapi:desktop:tea shop'],
    ['an empty name', projectId, ''],
    ['text outside the basic plane', projectId, 'pack:starter:🍵 Tee'],
    ['upper case project id', projectId.toUpperCase(), 'name'],
    ['a long name', projectId, 'x'.repeat(2000)],
  ];
}

function eventSeriesInputs() {
  return [
    ['a listing key', 'listing:6a0c6c5c-3c2a-4a55-9c43-0f2b4a1d9e10'],
    ['an empty key', ''],
    ['text outside the basic plane', 'reply:🍵'],
    ['a long key', 'digest:'.repeat(300)],
  ];
}

function actionPlanInputs() {
  const projectId = '7d3c2b1a-0f9e-4d8c-b7a6-5e4f3d2c1b0a';
  const runId = '11111111-2222-4333-8444-555555555555';
  return [
    ['no recommendation', projectId, runId, []],
    ['priority medium when none is given', projectId, runId, [{ title: 'Add a summary', reason: 'Answers cite summaries.', evidence: [0, 2] }]],
    ['each priority is kept, position is the place in the list', projectId, runId, [
      { title: 'A', reason: 'a', evidence: [], priority: 'high' },
      { title: 'B', reason: 'b', evidence: [1], priority: 'low' },
      { title: 'C', reason: 'c', evidence: [2, 3], priority: 'medium' },
      { title: 'D', reason: 'd', evidence: [4] },
    ]],
    ['a priority of null counts as none', projectId, runId, [{ title: 'E', reason: 'e', evidence: [0], priority: null }]],
  ];
}

function scheduleInputs() {
  const projectId = '7d3c2b1a-0f9e-4d8c-b7a6-5e4f3d2c1b0a';
  const schedule = (intervalMinutes) => ({ providerId: 'serpapi', capability: 'answers', input: { prompt: 'x' }, intervalMinutes });
  return [15, 60, 1440, 10080, 43200, 525600].map((minutes) => ['first due one interval from now: ' + minutes + ' min', projectId, schedule(minutes)]);
}

export async function pureRules({ file, old, during }) {
  const research = await old(built('research.service'));
  const cohorts = await old(built('answer-cohorts.service'), ['delta', 'group']);
  const authority = await old(built('site-authority'), ['reading', 'changeBetween']);
  const metrics = await old(built('destination-metrics'), ['runSite']);
  const { watchId } = await old(built('watch-id'));
  const { pinlerSeries } = await old(built('pinler-series'));
  const { actionPlan } = await old(built('worker.service'));
  const counts = {};
  const write = async (name, from, run, inputs) => {
    counts[name] = await namedCases(file, name, from, run, inputs);
  };
  await write('series', [api('research.service')], research.seriesFor, seriesInputs());
  await write('stable-json', [api('research.service')], research.stableJson, stableJsonInputs());
  const fromText = (text) => JSON.parse(text);
  const seriesOfText = (value, text, fields) => research.seriesFor(value, fromText(text), fields);
  await write('series-written', [api('research.service')], seriesOfText, writtenSeriesInputs());
  await write('stable-json-written', [api('research.service')], (text) => research.stableJson(fromText(text)), writtenStableJsonInputs());
  await write('page-parameters', [api('research.service')], research.pageFrom, pageInputs());
  await write('date-window', [api('answer-cohorts.service')], cohorts.dateWindow, windowInputs());
  await write('share-delta', [api('answer-cohorts.service')], cohorts.delta, shareInputs());
  await write('compared-group', [api('answer-cohorts.service')], cohorts.group, groupInputs());
  await write('project-site', [api('site-authority'), api('prospects')], authority.projectSite, domains.map((domain) => [JSON.stringify(domain), domain]));
  await write('target-site', [api('destination-metrics')], metrics.targetSite, targets.map((target) => [shown(target), target]));
  const runSiteCases = targets.flatMap((target) => [[shown(target) + ' with the own site', target, 'example.com'],
    [shown(target) + ' without the own site', target, null]]);
  await write('reading-site', [api('destination-metrics')], metrics.runSite, runSiteCases);
  await write('authority-reading', [api('site-authority')], authority.reading, readingInputs());
  await write('authority-change', [api('site-authority')], authority.changeBetween, changeInputs());
  await write('watch-id', [api('watch-id')], watchId, watchIdInputs());
  await write('event-series', [api('pinler-series')], pinlerSeries, eventSeriesInputs());
  await write('action-plan', [api('worker.service')], actionPlan, actionPlanInputs());
  await during({ moment }, () => write('schedule-first-due', [api('research.service')], research.scheduleRow, scheduleInputs()));
  return counts;
}

export const standingClock = moment;
