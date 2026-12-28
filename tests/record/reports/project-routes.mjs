// SPDX-License-Identifier: Apache-2.0
// T1005: the two project report routes over HTTP (`apps/api/src/project-reports.controller.ts`), the 300 group keys as the
// old route gives them, and the old service with more definitions than the old test installs.
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const fixturePath = 'apps/api/test/fixtures/source-availability-report.json';

// The rows a read shows: the definitions of the list, the groups of a report.
function rowsOf(body) {
  return body?.reports ?? body?.groups;
}

function assertShows(name, answer, empty) {
  const rows = rowsOf(answer.body);
  if (answer.status !== 200 || !Array.isArray(rows)) return;
  if (empty && rows.length) throw new Error('The case "' + name + '" is meant to show nothing and shows ' + rows.length + ' rows.');
  if (!empty && !rows.length) throw new Error('The case "' + name + '" is meant to show rows and shows none.');
}

function caseLine(input, output) {
  return JSON.stringify({ input: [input], output });
}

function writeCases(tools, name, from, lines) {
  tools.file(name, '{\n"from": ' + JSON.stringify(from) + ',\n"cases": [\n' + lines.join(',\n') + '\n]\n}\n');
}

async function ask(session, item, lines) {
  const { name, from, empty, ...request } = item;
  const answer = await session.request({ as: 'alpha', ...request });
  assertShows(name, answer, empty);
  const as = 'as' in request ? request.as : 'alpha';
  lines.push(caseLine({ name, ...(from ? { from } : {}), ...request, as }, answer));
  return answer;
}

// The requests of the old test, named after the lines of their assertions. The last four run after the old test moved the
// project to the workspace beta (line 107).
async function oldTestCases(session, ids, lines) {
  const at = (line) => 'apps/api/test/project-reports.test.mjs:' + line;
  const route = '/v1/projects/' + ids.projects['observed gaps'] + '/reports';
  const report = route + '/answer-topic-gaps';
  const extension = route + '/source-availability';
  const send = (item) => ask(session, item, lines);
  await send({ name: 'old test: the second definition of the list', from: at('47-49'), path: route, query: 'limit=1&offset=1' });
  await send({ name: 'old test: an unknown key', from: at('50'), path: report, authorization: 'Bearer bad', as: null });
  await send({ name: 'old test: the key of another workspace', from: at('51'), path: report, as: 'beta' });
  await send({ name: 'old test: an unknown report', from: at('52'), path: route + '/bogus' });
  await send({ name: 'old test: a group that is no key', from: at('53'), path: report, query: 'group=bad' });
  await send({ name: 'old test: 21 evidence records', from: at('54'), path: report, query: 'evidenceLimit=21' });
  const measured = await send({ name: 'old test: the first group with one evidence record', from: at('85-94'), path: report,
    query: 'limit=1&evidenceLimit=1' });
  const key = measured.body.groups[0].key;
  await send({ name: 'old test: the older evidence of one group', from: at('95-99'), path: report,
    query: 'group=' + key + '&evidenceLimit=1&evidenceOffset=1' });
  await send({ name: 'old test: the second group', from: at('100'), path: report, query: 'limit=1&offset=1' });
  await send({ name: 'old test: the installed definition', from: at('101-105'), path: extension });
  await session.raw.query("update projects set tenant = 'beta' where id = $1", [ids.projects['observed gaps']]);
  await send({ name: 'old test: the report after the move', from: at('108'), path: report,
    before: { move: 'observed gaps', to: 'beta' } });
  await send({ name: 'old test: the installed definition after the move', from: at('109'), path: extension });
  await send({ name: 'old test: the list after the move', from: at('110'), path: route });
  await send({ name: 'old test: the report for the new workspace', from: at('111'), path: report, as: 'beta' });
  await session.raw.query("update projects set tenant = 'alpha' where id = $1", [ids.projects['observed gaps']]);
  return key;
}

const pagingRefusals = [['no groups', 'limit=0'], ['201 groups', 'limit=201'], ['a limit with a sign', 'limit=%2B5'],
  ['a limit of another script', 'limit=%D9%A5'], ['a negative offset', 'offset=-1'], ['an offset past the range', 'offset=2147483648'],
  ['a limit given twice', 'limit=1&limit=2']];

function listCases(route, other, projectId) {
  return [
    { name: 'list: both definitions', path: route },
    { name: 'list: the first only', path: route, query: 'limit=1' },
    { name: 'list: after the last', path: route, query: 'offset=2', empty: true },
    { name: 'list: 200 at once', path: route, query: 'limit=200' },
    ...pagingRefusals.map(([name, query]) => ({ name: 'list: ' + name, path: route, query })),
    { name: 'list: a project of another workspace', path: other },
    { name: 'list: a project id that is no id', path: '/v1/projects/not-an-id/reports' },
    { name: 'list: a project id in capitals', path: '/v1/projects/' + projectId.toUpperCase() + '/reports' },
    { name: 'list: two refusals, wrong paging on a project of another workspace', path: other, query: 'limit=0' },
    { name: 'list: no key', path: route, as: null },
  ];
}

function readCases(route, other, key) {
  const report = route + '/answer-topic-gaps';
  const extension = route + '/source-availability';
  const hex = 'a'.repeat(64);
  return [
    { name: 'read: by question with three evidence records each', path: report },
    { name: 'read: by question and engine', path: extension },
    { name: 'read: the first group', path: report, query: 'limit=1' },
    { name: 'read: groups after the first', path: report, query: 'offset=1' },
    { name: 'read: after the last group', path: report, query: 'offset=50', empty: true },
    { name: 'read: one evidence record', path: report, query: 'evidenceLimit=1' },
    { name: 'read: evidence 2 and 3', path: report, query: 'evidenceLimit=2&evidenceOffset=2' },
    { name: 'read: evidence 5 and 6', path: report, query: 'evidenceLimit=2&evidenceOffset=4' },
    { name: 'read: evidence after the last', path: report, query: 'evidenceOffset=50' },
    { name: 'read: 20 evidence records', path: report, query: 'evidenceLimit=20' },
    { name: 'read: 21 evidence records', path: report, query: 'evidenceLimit=21' },
    { name: 'read: 200 evidence records', path: report, query: 'evidenceLimit=200' },
    { name: 'read: 201 evidence records', path: report, query: 'evidenceLimit=201' },
    { name: 'read: no evidence record', path: report, query: 'evidenceLimit=0' },
    { name: 'read: an empty evidence limit', path: report, query: 'evidenceLimit=' },
    { name: 'read: an evidence limit as text', path: report, query: 'evidenceLimit=three' },
    { name: 'read: an evidence limit of another script', path: report, query: 'evidenceLimit=%D9%A3' },
    { name: 'read: a negative evidence offset', path: report, query: 'evidenceOffset=-1' },
    ...pagingRefusals.map(([name, query]) => ({ name: 'read: ' + name, path: report, query })),
    { name: 'read: one group by its key', path: report, query: 'group=' + key },
    { name: 'read: one group by its key with its evidence page', path: report, query: 'group=' + key + '&evidenceLimit=2&evidenceOffset=2' },
    { name: 'read: a key of the other grouping', path: extension, query: 'group=' + key, empty: true },
    { name: 'read: a key nobody has', path: report, query: 'group=' + hex, empty: true },
    { name: 'read: a key in capitals', path: report, query: 'group=' + key.toUpperCase() },
    { name: 'read: a key of 63 signs', path: report, query: 'group=' + key.slice(1) },
    { name: 'read: a key of 65 signs', path: report, query: 'group=' + key + 'a' },
    { name: 'read: an empty key', path: report, query: 'group=' },
    { name: 'read: a key given twice', path: report, query: 'group=' + key + '&group=' + key },
    { name: 'read: a key with a line end', path: report, query: 'group=' + key + '%0A' },
    { name: 'read: a report id in capitals', path: route + '/ANSWER-TOPIC-GAPS' },
    { name: 'read: a report id with a space after it', path: route + '/answer-topic-gaps%20' },
    { name: 'read: a report id of another script', path: route + '/%C3%A9' },
    { name: 'read: a project of another workspace', path: other + '/answer-topic-gaps' },
    { name: 'read: no key', path: report, as: null },
    { name: 'order: wrong paging of groups and of evidence', path: report, query: 'limit=0&evidenceLimit=0' },
    { name: 'order: wrong paging of evidence on a project of another workspace', path: other + '/answer-topic-gaps', query: 'evidenceLimit=0' },
    { name: 'order: an unknown report on a project of another workspace', path: other + '/bogus' },
    { name: 'order: a bad group on an unknown report', path: route + '/bogus', query: 'group=bad' },
    { name: 'order: 21 evidence records on a project of another workspace', path: other + '/answer-topic-gaps', query: 'evidenceLimit=21' },
    { name: 'order: 21 evidence records with a bad group', path: report, query: 'group=bad&evidenceLimit=21' },
    { name: 'order: 201 evidence records with a bad group', path: report, query: 'group=bad&evidenceLimit=201' },
  ];
}

// The 300 groups of the keys project, six pages of 50, then one case per group key in the order of the route.
async function keyCases(tools, session, ids, lines, world) {
  const route = '/v1/projects/' + ids.projects.keys + '/reports/source-availability';
  const groups = [];
  for (let offset = 0; offset < 300; offset += 50) {
    const answer = await ask(session, { name: 'keys: page at ' + offset, path: route, query: 'limit=50&evidenceLimit=1&offset=' + offset },
      lines);
    groups.push(...answer.body.groups);
  }
  if (groups.length !== 300) throw new Error('The keys project shows ' + groups.length + ' groups, not 300.');
  const sent = new Map(world.runs.filter((run) => run.project === 'keys').map((run) => [run.id, run.observations[0].details]));
  const keyLines = groups.map((group) => {
    const details = sent.get(group.evidence[0].runId);
    const input = { question: group.question, engine: group.engine, sent: { prompt: details.prompt, engine: details.engine ?? null } };
    return JSON.stringify({ input: [input], output: group.key });
  });
  writeCases(tools, 'group-keys.json', ['apps/api/src/project-reports.service.ts:39'], keyLines);
  return keyLines.length;
}

// The old service built as Nest builds it, with more definitions: the list order, and all eight buckets in both groupings.
async function moreDefinitions(tools, session, ids) {
  const { readFile } = await import('node:fs/promises');
  const base = JSON.parse(await readFile(tools.oldPath(fixturePath), 'utf8'));
  const buckets = ['competing-no-owned', 'owned-cited', 'other-sources', 'empty-list', 'partial-list', 'missing-list', 'unattributed', 'no-answer'];
  const definitions = [
    { ...base, id: 'z9', title: 'Last' }, { ...base, id: 'a-b', title: 'Hyphen' }, { ...base, id: 'ab', title: 'Letters' },
    { ...base, id: 'a1', title: 'Digit' },
    { ...base, id: 'all-question', title: 'All by question', groupBy: 'question', include: buckets },
    { ...base, id: 'all-engine', title: 'All by question and engine', groupBy: 'question-engine', include: buckets },
  ];
  const folder = await mkdtemp(join(tmpdir(), 'g27-more-'));
  const paths = [tools.oldPath(fixturePath)];
  for (const definition of definitions) {
    const path = join(folder, definition.id + '.json');
    await writeFile(path, JSON.stringify(definition, null, 2));
    paths.push(path);
  }
  const { ProjectReports } = await tools.old('apps/api/dist/project-reports.service.js');
  const { ResearchDatabase } = await tools.old('apps/api/dist/database.js');
  const { ResearchService, pageFrom } = await tools.old('apps/api/dist/research.service.js');
  const before = process.env.PINLER_REPORT_DEFINITIONS;
  let service;
  try {
    process.env.PINLER_REPORT_DEFINITIONS = paths.join(',');
    service = new ProjectReports(session.app.get(ResearchDatabase), session.app.get(ResearchService));
  } finally {
    if (before === undefined) delete process.env.PINLER_REPORT_DEFINITIONS;
    else process.env.PINLER_REPORT_DEFINITIONS = before;
    await rm(folder, { recursive: true, force: true });
  }
  const lines = [];
  const call = async (name, method, project, args) => {
    const page = pageFrom(args.limit, args.offset);
    const evidence = pageFrom(args.evidenceLimit ?? '3', args.evidenceOffset);
    const projectId = ids.projects[project];
    const result = method === 'list' ? await service.list('alpha', projectId, page)
      : await service.read('alpha', projectId, args.reportId, page, evidence, args.group);
    const output = JSON.parse(JSON.stringify(result));
    assertShows(name, { status: 200, body: output }, false);
    lines.push(caseLine({ name, method, project, tenant: 'alpha', ...args }, output));
  };
  await call('list: seven definitions in order', 'list', 'edges', {});
  await call('all buckets by question: edges', 'read', 'edges', { reportId: 'all-question', limit: '50', evidenceLimit: '20' });
  await call('all buckets by question and engine: edges', 'read', 'edges', { reportId: 'all-engine', limit: '50', evidenceLimit: '20' });
  await call('all buckets by question and engine: the old test', 'read', 'observed gaps',
    { reportId: 'all-engine', limit: '50', evidenceLimit: '20' });
  const settingNames = ['<old>/' + fixturePath, ...definitions.map((definition) => definition.id + '.json')];
  tools.file('more-definitions.json', '{\n"from": ["apps/api/src/project-reports.service.ts"],\n"setting": ' + JSON.stringify(settingNames) +
    ',\n"definitions": ' + JSON.stringify(definitions) + ',\n"cases": [\n' + lines.join(',\n') + '\n]\n}\n');
  return lines.length;
}

export async function projectRouteFiles(tools, session, ids, world) {
  const lines = [];
  await oldTestCases(session, ids, lines);
  const route = '/v1/projects/' + ids.projects.edges + '/reports';
  const other = '/v1/projects/' + ids.projects.foreign + '/reports';
  for (const item of listCases(route, other, ids.projects.edges)) await ask(session, item, lines);
  const edge = await session.request({ as: 'alpha', path: route + '/answer-topic-gaps' });
  const key = edge.body.groups[0].key;
  for (const item of readCases(route, other, key)) await ask(session, item, lines);
  const empty = '/v1/projects/' + ids.projects.empty + '/reports';
  await ask(session, { name: 'read: a project without answers', path: empty + '/source-availability', empty: true }, lines);
  await ask(session, { name: 'read: the old test project by question and engine', path: '/v1/projects/' + ids.projects['observed gaps'] +
    '/reports/source-availability', query: 'evidenceLimit=20' }, lines);
  const routeCount = lines.length;
  const keys = await keyCases(tools, session, ids, lines, world);
  writeCases(tools, 'routes-reports.json', ['apps/api/src/project-reports.controller.ts', 'apps/api/src/project-reports.service.ts',
    'apps/api/test/project-reports.test.mjs'], lines);
  const more = await moreDefinitions(tools, session, ids);
  return { 'routes-reports': lines.length, 'group-keys': keys, 'more-definitions': more, routeCount };
}
