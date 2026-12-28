// SPDX-License-Identifier: Apache-2.0
// T1003: the three audit routes of the old server, asked over HTTP: the requests of the two old API tests, each named
// after the lines of its assertions, then the edges of dates, paging, ties and refusals over the made-up world of
// `edge-world.mjs`.
import { edgeWorld } from './edge-world.mjs';
import { insertProject, insertRun } from './old-app.mjs';
import { storeWorld, worldText } from './old-worlds.mjs';

const unknownRun = '5d2c7a1e-0b6f-4c1d-9e8a-2f3b4c5d6e7f';
const unknownProject = '0f1e2d3c-4b5a-4968-8776-655443322110';
const version7 = '019b2a4e-8c3d-7f10-9a2b-3c4d5e6f7a8b';
const nil = '00000000-0000-0000-0000-000000000000';

function caseLine(input, answer) {
  return JSON.stringify({ input: [input], output: answer });
}

// The rows a read shows: audits of the history and the campaign, pages of a comparison.
function rowsOf(body) {
  return body?.items ?? body?.pages;
}

// A read that is meant to show rows and shows none proves nothing, so it stops the generator; a case that shows none
// on purpose says so with `empty`.
function assertShows(name, answer, empty) {
  const rows = rowsOf(answer.body);
  if (answer.status !== 200 || !Array.isArray(rows)) return;
  if (empty && rows.length) throw new Error('The case "' + name + '" is meant to show nothing and shows ' + rows.length + ' rows.');
  if (!empty && !rows.length) throw new Error('The case "' + name + '" is meant to show rows and shows none.');
}

async function ask(session, item) {
  const { name, from, empty, ...request } = item;
  const answer = await session.request({ as: 'alpha', ...request });
  assertShows(name, answer, empty);
  const as = 'as' in request ? request.as : 'alpha';
  return caseLine({ name, ...(from ? { from } : {}), ...request, as }, answer);
}

function historyOldTest(ids) {
  const root = '/v1/projects/' + ids.projects.project + '/audit-history';
  const base = root + '/' + ids.runs.before + '/compare/';
  const at = (line) => 'apps/api/test/audit-history.test.mjs:' + line;
  return {
    history: [
      { name: 'one day holds the audit at its first moment', from: at('117-125'), path: root, query: 'from=2025-02-02&to=2025-02-02' },
      { name: 'two of five with more after them', from: at('126-132'), path: root, query: 'limit=2' },
      { name: 'a project of another workspace', from: at('161'), path: root, as: 'beta' },
      { name: 'the thirtieth of February', from: at('155'), path: root, query: 'from=2025-02-30' },
      { name: 'an end before the start', from: at('156'), path: root, query: 'from=2025-05-02&to=2025-05-01' },
      { name: 'fifty-one entries', from: at('157'), path: root, query: 'limit=51' },
    ],
    comparison: [
      { name: 'the first page of one', from: at('134-143'), path: base + ids.runs.after, query: 'limit=1' },
      { name: 'the second page of one', from: at('144-149'), path: base + ids.runs.after, query: 'limit=1&offset=1' },
      { name: 'an audit of another project', from: at('151'), path: base + ids.runs.other },
      { name: 'an audit of another series', from: at('152'), path: base + ids.runs.different },
      { name: 'a failed audit', from: at('153'), path: base + ids.runs.failed },
      { name: 'the baseline itself', from: at('154'), path: base + ids.runs.before },
      { name: 'a comparison in another workspace', from: at('162'), path: base + ids.runs.after, as: 'beta' },
    ],
  };
}

function campaignOldTest(ids) {
  const root = '/v1/projects/' + ids.projects.project + '/audit-campaign';
  const anchor = 'anchorRunId=' + ids.runs.anchor;
  const interval = '&from=2026-03-01&to=2026-03-06';
  const at = (line) => 'apps/api/test/audit-campaign.test.mjs:' + line;
  const refused = (name, line, query) => ({ name, from: at(line), path: root, query });
  return [
    { name: 'the whole campaign in its dates', from: at('81-102'), path: root, query: anchor + interval },
    { name: 'one audit whose baseline lies behind the page', from: at('103-105'), path: root, query: anchor + interval + '&limit=1&offset=4' },
    { name: 'a page after the last audit', from: at('106'), path: root, query: anchor + interval + '&offset=99', empty: true },
    { name: 'one day has no baseline', from: at('107'), path: root, query: anchor + '&from=2026-03-03&to=2026-03-03' },
    { name: 'the baseline is the newest earlier audit inside the dates', from: at('108'), path: root, query: anchor + '&to=2026-03-01' },
    refused('an anchor of another workspace', '109-111', 'anchorRunId=' + ids.runs['foreign audit']),
    refused('an anchor of another project', '109-111', 'anchorRunId=' + ids.runs['sibling audit']),
    refused('an anchor of another provider', '109-111', 'anchorRunId=' + ids.runs['other provider']),
    refused('an anchor nobody stored', '109-111', 'anchorRunId=' + unknownRun),
    { name: 'the campaign in another workspace', from: at('112'), path: root, query: anchor, as: 'beta' },
    refused('an unknown discovery', '113', 'anchorRunId=' + ids.runs.ambiguous),
    refused('page text that is null', '113', 'anchorRunId=' + ids.runs.malformed),
    refused('an empty series', '113', 'anchorRunId=' + ids.runs['no series']),
    refused('no anchor', '114-116', undefined),
    refused('an anchor that is no id', '114-116', 'anchorRunId=bad'),
    refused('the thirtieth of February', '114-116', anchor + '&from=2026-02-30'),
    refused('an end before the start', '114-116', anchor + '&from=2026-03-04&to=2026-03-01'),
    refused('fifty-one entries', '114-116', anchor + '&limit=51'),
    refused('an offset below zero', '114-116', anchor + '&offset=-1'),
  ];
}

const pagingQueries = [
  ['no paging', undefined], ['fifty', 'limit=50'], ['one', 'limit=1'], ['zero', 'limit=0'], ['fifty-one', 'limit=51'],
  ['two hundred', 'limit=200'], ['two hundred and one', 'limit=201'], ['below zero', 'limit=-1'], ['a fraction', 'limit=1.5'],
  ['a leading zero', 'limit=05'], ['empty', 'limit='], ['a word', 'limit=abc'], ['past the safe whole numbers', 'limit=9007199254740993'],
  ['given twice', 'limit=1&limit=2'], ['a plus sign', 'limit=%2B5'], ['a space before', 'limit=%205'],
  ['the largest offset', 'offset=2147483647', true], ['past the largest offset', 'offset=2147483648'], ['an offset below zero', 'offset=-1'],
  ['three after three', 'limit=3&offset=3'], ['an offset past the end', 'offset=500', true],
  ['a digit of another script', 'limit=%D9%A5'], ['a digit of full width', 'limit=%EF%BC%95'],
];

const dateQueries = [
  ['one day', 'from=2025-02-01&to=2025-02-01'], ['a start only', 'from=2025-02-01'], ['an end only', 'to=2025-01-31'],
  ['a reversed range', 'from=2025-02-02&to=2025-02-01'], ['the year 0000', 'from=0000-01-01'], ['the year 0001', 'from=0001-01-01'],
  ['the year 9999', 'to=9999-12-31'], ['the twenty-ninth of February 2025', 'from=2025-02-29'],
  ['a leap day', 'from=2024-02-29&to=2024-02-29'], ['the twenty-ninth of February 1900', 'from=1900-02-29'],
  ['the twenty-ninth of February 2000', 'from=2000-02-29&to=2000-02-29', true], ['the thirtieth of February', 'from=2025-02-30'],
  ['month thirteen', 'from=2025-13-01'], ['month zero', 'from=2025-00-10'], ['the thirty-first of April', 'from=2025-04-31'],
  ['digits left out', 'from=2025-2-1'], ['a date with its time', 'from=2025-02-01T00:00:00Z'], ['a space before', 'from=%202025-02-01'],
  ['an empty start', 'from='], ['a start given twice', 'from=2025-02-01&from=2025-02-02'], ['an end on the thirtieth', 'to=2025-02-30'],
  ['two wrong forms', 'from=bad&to=worse'], ['a wrong date before a wrong form', 'from=2025-02-30&to=bad'],
  ['a wrong form before a wrong date', 'from=bad&to=2025-02-30'], ['a reversed range with a wrong form', 'from=2025-02-02&to=bad'],
  ['the ties of one millisecond', 'from=2025-03-01&to=2025-03-01'], ['a year of five digits', 'from=12025-01-01'],
  ['digits of another script', 'from=%D9%A2%D9%A0%D9%A2%D9%A5-%D9%A0%D9%A2-%D9%A0%D9%A1'],
  ['a day that holds its last microsecond', 'from=2025-01-31&to=2025-01-31'],
];

function historyEdges(ids) {
  const project = ids.projects.edges;
  const root = '/v1/projects/' + project + '/audit-history';
  const cases = [];
  for (const [name, query, empty] of pagingQueries) cases.push({ name: 'paging: ' + name, path: root, query, empty });
  for (const [name, query, empty] of dateQueries) cases.push({ name: 'dates: ' + name, path: root, query, empty });
  const other = (id) => '/v1/projects/' + id + '/audit-history';
  cases.push(
    { name: 'refusal: a project id that is no id', path: other('bad') },
    { name: 'refusal: a wrong id before wrong paging', path: other('bad'), query: 'limit=51' },
    { name: 'refusal: wrong paging before an unknown project', path: other(unknownProject), query: 'limit=51' },
    { name: 'refusal: an unknown project before wrong dates', path: other(unknownProject), query: 'from=bad' },
    { name: 'refusal: wrong paging before wrong dates', path: root, query: 'limit=0&from=bad' },
    { name: 'refusal: a project of version 7 nobody has', path: other(version7) },
    { name: 'refusal: the nil id', path: other(nil) },
    { name: 'refusal: a project id in capitals', path: other(project.toUpperCase()) },
    { name: 'refusal: a project of another workspace', path: root, as: 'beta' },
    { name: 'two refusals: wrong paging on a project of another workspace', path: root, query: 'limit=51', as: 'beta' },
    { name: 'two refusals: wrong dates on a project of another workspace', path: root, query: 'from=bad', as: 'beta' },
    { name: 'refusal: no credential', path: root, as: null },
    { name: 'refusal: a key nobody has', path: root, as: null, authorization: 'Bearer ' + 'x'.repeat(40) },
    { name: 'the other workspace reads its own project', path: other(ids.projects.foreign), as: 'beta' },
  );
  return cases;
}

function comparisonEdges(ids) {
  const project = ids.projects.edges;
  const run = (name) => ids.runs[name];
  const path = (before, after, of = project) => '/v1/projects/' + of + '/audit-history/' + before + '/compare/' + after;
  const pair = (name, before, after, query) => ({ name, path: path(before, after), query });
  return [
    pair('a pair of one scope', run('pair first'), run('pair later')),
    pair('paging: one page of one', run('pair first'), run('pair later'), 'limit=1'),
    { ...pair('paging: an offset past the last page', run('pair first'), run('pair later'), 'offset=99'), empty: true },
    pair('paging: fifty-one', run('pair first'), run('pair later'), 'limit=51'),
    pair('paging: zero', run('pair first'), run('pair later'), 'limit=0'),
    pair('two audits in the same millisecond', run('pair first'), run('pair in the same millisecond')),
    pair('a later baseline', run('pair later'), run('pair first')),
    pair('one audit with itself', run('pair first'), run('pair first')),
    pair('a running audit after a completed one', run('pair first'), run('pair running')),
    pair('a running audit before a completed one', run('pair running'), run('pair first')),
    pair('a failed baseline', run('pair failed'), run('pair later')),
    pair('another limit', run('pair first'), run('pair of another limit')),
    pair('two audits without a series', run('pair without a series'), run('pair without a series, later')),
    pair('an audit of another project', run('pair first'), run('pair of another project')),
    pair('two audits nobody stored', unknownRun, version7),
    pair('an unknown audit before a running one', unknownRun, run('pair running')),
    pair('a running audit before a later baseline', run('pair later'), run('pair running')),
    pair('a later baseline of another scope', run('pair of another limit'), run('pair first')),
    pair('a current audit that is no id', run('pair first'), 'bad'),
    pair('a baseline that is no id', 'bad', run('pair later')),
    pair('a baseline id in capitals', run('pair first').toUpperCase(), run('pair later')),
    pair('wrong paging before an unknown audit', unknownRun, version7, 'limit=51'),
    { name: 'a wrong project id before a wrong audit id', path: path('bad', 'worse', 'bad') },
    { name: 'a project of another workspace', path: path(run('pair first'), run('pair later')), as: 'beta' },
    { name: 'two refusals: wrong paging on a project of another workspace', path: path(run('pair first'), run('pair later')),
      query: 'limit=51', as: 'beta' },
    { name: 'two refusals: a failed audit on a project of another workspace', path: path(run('pair failed'), run('pair later')),
      as: 'beta' },
    { name: 'an unknown project', path: path(run('pair first'), run('pair later'), unknownProject) },
  ];
}

function campaignEdges(ids) {
  const run = (name) => ids.runs[name];
  const root = '/v1/projects/' + ids.projects.edges + '/audit-campaign';
  const anchor = (name) => 'anchorRunId=' + run(name);
  const dates = '&from=2025-06-01&to=2025-06-06';
  const item = (name, query, extra = {}) => ({ name, path: root, query, ...extra });
  const cases = [
    item('a campaign in its dates', anchor('campaign fifth') + dates),
    item('a campaign without dates', anchor('campaign fifth')),
    item('an anchor after the dates', anchor('campaign anchor after the dates') + dates),
    item('a start that leaves out the baseline of a tie', anchor('campaign fifth') + '&from=2025-06-02&to=2025-06-06'),
    item('a baseline behind the page', anchor('campaign fifth') + dates + '&limit=1&offset=1'),
    item('two after one', anchor('campaign fifth') + dates + '&limit=2&offset=1'),
    item('an offset past the end', anchor('campaign fifth') + dates + '&offset=99', { empty: true }),
    item('paging: fifty-one', anchor('campaign fifth') + '&limit=51'),
    item('paging: zero', anchor('campaign fifth') + '&limit=0'),
    item('paging: an offset below zero', anchor('campaign fifth') + '&offset=-1'),
  ];
  for (const name of ['campaign page text and a sitemap', 'campaign links and a sitemap', 'campaign address that does not parse',
    'campaign sitemap that does not parse', 'campaign unknown discovery', 'campaign series of spaces', 'campaign limit of zero',
    'campaign input that is a list', 'campaign limit that is true', 'campaign page text that is null',
    'campaign address of the wrong type']) {
    cases.push(item('an anchor without a clear scope: ' + name.replace('campaign ', ''), anchor(name)));
  }
  const other = '/v1/projects/' + unknownProject + '/audit-campaign';
  cases.push(
    item('an anchor that is a date run', anchor('a tie at microsecond 123001')),
    item('an anchor of another project', anchor('another project')),
    item('an anchor of another capability', anchor('another capability')),
    item('an anchor in capitals', 'anchorRunId=' + run('campaign fifth').toUpperCase() + dates),
    item('an anchor given twice', anchor('campaign fifth') + '&' + anchor('campaign first')),
    item('order: wrong dates before an unknown anchor', 'anchorRunId=' + unknownRun + '&from=bad'),
    item('order: wrong dates before an anchor without a clear scope', anchor('campaign limit of zero') + '&from=bad'),
    item('order: wrong paging before an unknown anchor', 'anchorRunId=' + unknownRun + '&limit=51'),
    item('order: no anchor and wrong paging', 'limit=51'),
    { name: 'order: an unknown project before wrong dates', path: other, query: 'anchorRunId=' + unknownRun + '&from=bad' },
    { name: 'order: a wrong project id before no anchor', path: '/v1/projects/bad/audit-campaign' },
    item('another workspace', anchor('campaign fifth'), { as: 'beta' }),
    item('two refusals: wrong dates on a project of another workspace', anchor('campaign fifth') + '&from=bad', { as: 'beta' }),
    item('two refusals: wrong paging on a project of another workspace', anchor('campaign fifth') + '&limit=51', { as: 'beta' }),
    item('two refusals: an unclear anchor on a project of another workspace', anchor('campaign limit of zero'), { as: 'beta' }),
  );
  return cases;
}

function bigCampaign(ids) {
  const anchor = 'anchorRunId=' + ids.runs['big 300'];
  const root = '/v1/projects/' + ids.projects.big;
  const cases = [];
  for (let offset = 0; offset <= 300; offset += 50) {
    const empty = offset === 300;
    cases.push({ name: 'acceptance 7: campaign page at ' + offset, path: root + '/audit-campaign', query: anchor + '&limit=50&offset=' + offset,
      empty });
    cases.push({ name: 'acceptance 7: history page at ' + offset, path: root + '/audit-history', query: 'limit=50&offset=' + offset, empty });
  }
  cases.push({ name: 'acceptance 7: seven from the ninety-ninth', path: root + '/audit-campaign', query: anchor + '&limit=7&offset=98' });
  return cases;
}

async function askAll(session, list) {
  const lines = [];
  for (const item of list) lines.push(await ask(session, item));
  return lines;
}

function file(from, header, lines) {
  return '{\n"from": ' + JSON.stringify(from) + ',\n' + header + '"cases": [\n' + lines.join(',\n') + '\n]\n}\n';
}

const worlds = '"worlds": "the projects and runs of archives-old-audit-history.json, archives-old-audit-campaign.json and ' +
  'routes-world.json",\n';

export async function routeFiles(tools, session, stored) {
  const edges = edgeWorld();
  const edgeIds = await storeWorld(session, edges, { insertProject, insertRun });
  const text = worldText(edges, edgeIds);
  const header = '"projects": ' + JSON.stringify(text.projects) + ',\n"runs": [\n' +
    text.runs.map((run) => JSON.stringify(run)).join(',\n') + '\n],\n';
  tools.file('routes-world.json', '{\n"from": ' + JSON.stringify([edges.from]) + ',\n' + header.replace(/,\n$/, '\n') + '}\n');
  const oldHistory = historyOldTest(stored.history.ids);
  const history = await askAll(session, [...oldHistory.history, ...historyEdges(edgeIds)]);
  const comparison = await askAll(session, [...oldHistory.comparison, ...comparisonEdges(edgeIds)]);
  const campaign = await askAll(session, [...campaignOldTest(stored.campaign.ids), ...campaignEdges(edgeIds), ...bigCampaign(edgeIds)]);
  const controller = 'apps/api/src/audit-history.controller.ts';
  tools.file('routes-history.json', file([controller, 'apps/api/src/audit-history.service.ts'], worlds, history));
  tools.file('routes-comparison.json', file([controller, 'apps/api/src/audit-history.service.ts'], worlds, comparison));
  tools.file('routes-campaign.json', file([controller, 'apps/api/src/audit-campaign.service.ts'], worlds, campaign));
  return { 'routes-world': text.runs.length, 'routes-history': history.length, 'routes-comparison': comparison.length,
    'routes-campaign': campaign.length };
}
