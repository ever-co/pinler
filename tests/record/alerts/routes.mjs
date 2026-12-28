// SPDX-License-Identifier: Apache-2.0
// T903 and T982, the routes: the old app (`apps/api/dist/app.js`) on a database of this lane, asked over HTTP on this
// machine. `routes.json` follows the seven alert operations of `apps/api/src/alerts.controller.ts` in one order, each
// answer as the old app gave it; `routes-access.json` asks every operation with every kind of credential. Rows the
// routes need but do not make (projects, runs, alerts in each state) are stored directly, as the old worker would.
import { mkdtemp, realpath, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { caseFile } from './messages.mjs';
import { withSettings } from './stand-ins.mjs';

const start = '2026-09-01T00:00:00.000Z';
const keys = { main: 'made-up-golden-operator-key-of-main-0001', other: 'made-up-golden-operator-key-of-other-0002' };
const unknownId = '6c1d6a52-3f0e-4a5b-9d1e-00000000ffff';
const inboxRule = '{"trigger":"run-failed","sinkId":"inbox"}';
const fileRule = '{"trigger":"rank-changed","sinkId":"local-file"}';
const uuidText = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/gi;

// Ids the database made become marks; ids of the setup keep the names the routes use for them.
function marker() {
  const marks = new Map([[unknownId, '<unknown id>']]);
  let count = 0;
  const name = (value, label) => marks.set(value.toLowerCase(), label);
  const markOf = (found) => {
    const key = found.toLowerCase();
    if (!marks.has(key)) {
      count += 1;
      marks.set(key, '<id:' + count + '>');
    }
    const mark = marks.get(key);
    if (found !== key) return mark.replace('>', ' in capitals>');
    return mark;
  };
  function mark(value) {
    if (Array.isArray(value)) return value.map(mark);
    if (value && typeof value === 'object') return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, mark(item)]));
    if (typeof value === 'string') return value.replace(uuidText, markOf);
    return value;
  }
  return { name, mark };
}

const kinds = ['run-failed', 'rank-changed', 'listing-removed', 'outreach-needs-you', 'pitch-drafted', 'mention-live',
  'mention-removed', 'submissions-weekly'];
const post = (name, path, body, more = {}) => ({ name, method: 'POST', path, body, ...more });
const get = (name, path, more = {}) => ({ name, method: 'GET', path, ...more });
const rules = '/v1/projects/{project}/alert-rules';
const state = (rule) => '/v1/projects/{project}/alert-rules/{' + rule + '}/state';
const alerts = '/v1/projects/{project}/alerts';
const alert = (which, action) => '/v1/projects/{project}/alerts/{' + which + '}/' + action;
const at = (project, path) => path.replace('{project}', '{' + project + '}');

const ruleSteps = [
  get('the channels of a workspace with local-file granted', '/v1/projects/{project}/alert-sinks', { shows: true }),
  get('the channels of a workspace without grants', '/v1/projects/{other project}/alert-sinks', { as: 'other', shows: true }),
  get('the rules of a new project', rules),
  get('the alerts of a new project', alerts),
  post('a rule for failed runs to the inbox', rules, inboxRule, { save: 'inbox rule' }),
  post('the same rule again gives the same rule', rules, inboxRule),
  post('the same rule asked twice at once', rules, fileRule, { together: 2, save: 'file rule' }),
  ...kinds.slice(2).map((kind) => post('a rule for ' + kind + ' to the inbox', rules, JSON.stringify({ trigger: kind, sinkId: 'inbox' }))),
  post('a rule for rank-changed to the inbox', rules, '{"trigger":"rank-changed","sinkId":"inbox"}'),
  get('the rules of the project, newest first', rules, { shows: true }),
  post('a kind that does not exist', rules, '{"trigger":"budget-exceeded","sinkId":"inbox"}'),
  post('a kind with a capital', rules, '{"trigger":"Run-failed","sinkId":"inbox"}'),
  post('a kind with a space before it', rules, '{"trigger":" run-failed","sinkId":"inbox"}'),
  post('a kind with an accented letter', rules, '{"trigger":"rün-failed","sinkId":"inbox"}'),
  post('a kind as a number', rules, '{"trigger":42,"sinkId":"inbox"}'),
  post('no kind', rules, '{"sinkId":"inbox"}'),
  post('no channel', rules, '{"trigger":"run-failed"}'),
  post('an empty object', rules, '{}'),
  post('an empty body', rules, ''),
  post('a body of null', rules, 'null'),
  post('a body that is a list', rules, '[]'),
  post('a body that is text', rules, '"run-failed"'),
  post('a body cut short', rules, '{"trigger":'),
  post('good JSON sent as plain text', rules, inboxRule, { type: 'text/plain' }),
  post('a member the rule does not have', rules, '{"trigger":"run-failed","sinkId":"inbox","extra":1}'),
  post('a channel id with a capital', rules, '{"trigger":"run-failed","sinkId":"Inbox"}'),
  post('a channel id empty', rules, '{"trigger":"run-failed","sinkId":""}'),
  post('a channel id of 64 characters', rules, JSON.stringify({ trigger: 'run-failed', sinkId: 'a'.repeat(64) })),
  post('a channel id of 65 characters', rules, JSON.stringify({ trigger: 'run-failed', sinkId: 'a'.repeat(65) })),
  post('a channel id with an accented letter', rules, '{"trigger":"run-failed","sinkId":"ínbox"}'),
  post('a channel id of letters that are not Latin', rules, '{"trigger":"run-failed","sinkId":"канал"}'),
  post('a channel that is not installed', rules, '{"trigger":"run-failed","sinkId":"email"}'),
  post('a channel not granted to the workspace', at('other project', rules), fileRule, { as: 'other' }),
  post('a channel id written with an escape', rules, '{"trigger":"run-failed","sinkId":"\\u0069nbox"}'),
  post('a kind given twice: the last counts', rules, '{"trigger":"budget-exceeded","trigger":"run-failed","sinkId":"inbox"}'),
  post('a project of another workspace', rules, inboxRule, { as: 'other' }),
  post('a project of another workspace and a bad body', rules, '{"trigger":"budget-exceeded"}', { as: 'other' }),
  post('a project of another workspace and a channel it may not use', rules, fileRule, { as: 'other' }),
  post('a project that does not exist', at('unknown', rules), inboxRule),
  post('a project id that is not an id', '/v1/projects/not-an-id/alert-rules', inboxRule),
  post('a project id that is not an id and a bad body', '/v1/projects/not-an-id/alert-rules', '{}'),
  post('a project id in capitals', at('project in capitals', rules), inboxRule),
  post('a project id of zeros', '/v1/projects/00000000-0000-0000-0000-000000000000/alert-rules', inboxRule),
  post('pause a rule', state('inbox rule'), '{"enabled":false}'),
  post('pause a paused rule', state('inbox rule'), '{"enabled":false}'),
  post('resume a rule', state('inbox rule'), '{"enabled":true}'),
  post('enabled as text', state('inbox rule'), '{"enabled":"true"}'),
  post('enabled as a number', state('inbox rule'), '{"enabled":1}'),
  post('enabled null', state('inbox rule'), '{"enabled":null}'),
  post('enabled missing', state('inbox rule'), '{}'),
  post('a member the state does not have', state('inbox rule'), '{"enabled":true,"extra":1}'),
  post('enabled given twice: the last counts', state('inbox rule'), '{"enabled":true,"enabled":false}'),
  post('resume it again', state('inbox rule'), '{"enabled":true}'),
  post('a rule that does not exist', state('unknown'), '{"enabled":true}'),
  post('a rule that does not exist and a bad body', state('unknown'), '{"enabled":"yes"}'),
  post('a rule id that is not an id', rules + '/not-an-id/state', '{"enabled":true}'),
  post('a rule id that is not an id and a bad body', rules + '/not-an-id/state', '{"enabled":"yes"}'),
  post('a rule of this workspace asked through another project', at('peer project', state('inbox rule')), '{"enabled":false}'),
  post('a rule asked by another workspace', state('inbox rule'), '{"enabled":false}', { as: 'other' }),
  { setup: 'a rule for a channel that is no longer installed' },
  post('resume a rule whose channel is no longer installed', state('ungranted rule'), '{"enabled":true}'),
  post('pause a rule whose channel is no longer installed', state('ungranted rule'), '{"enabled":false}'),
];

// The page cases that show rows; each of the others shows fewer or none, or is refused.
const showingPages = ['no limit gives 25', 'limit 1', 'limit 200 gives all 27', 'limit 01', 'offset 25',
  'offset 26 with limit 1', 'a member the page does not have'];

const pageSteps = [
  ['no limit gives 25', ''],
  ['limit 1', '?limit=1'],
  ['limit 200 gives all 27', '?limit=200'],
  ['limit 201', '?limit=201'],
  ['limit 0', '?limit=0'],
  ['limit empty', '?limit='],
  ['limit not a number', '?limit=abc'],
  ['limit 1.5', '?limit=1.5'],
  ['limit -1', '?limit=-1'],
  ['limit +1', '?limit=%2B1'],
  ['limit 01', '?limit=01'],
  ['limit with a space before it', '?limit=%201'],
  ['limit in digits that are not Latin', '?limit=%D9%A3'],
  ['limit beyond the safe integers', '?limit=9007199254740993'],
  ['limit given twice', '?limit=1&limit=2'],
  ['offset 25', '?offset=25'],
  ['offset 26 with limit 1', '?limit=1&offset=26'],
  ['offset 27 shows nothing', '?offset=27'],
  ['offset 2147483647', '?offset=2147483647'],
  ['offset 2147483648', '?offset=2147483648'],
  ['offset empty', '?offset='],
  ['offset -1', '?offset=-1'],
  ['a member the page does not have', '?limit=1&order=asc'],
].map(([name, query]) => get('page: ' + name, at('paged project', alerts) + query, { shows: showingPages.includes(name) }));

const alertSteps = [
  { setup: 'alerts in every state' },
  get('the alerts of the project, newest first', alerts, { shows: true }),
  ...pageSteps,
  get('the alerts of a project of another workspace', alerts, { as: 'other' }),
  get('the alerts of another workspace with a bad limit', alerts + '?limit=abc', { as: 'other' }),
  get('the alerts of a project that does not exist with a bad limit', at('unknown', alerts) + '?limit=abc'),
  post('mark an alert read', alert('delivered alert', 'read'), ''),
  post('mark it read again keeps the first time', alert('delivered alert', 'read'), ''),
  post('mark read with a body', alert('queued alert', 'read'), '{"anything":1}'),
  post('mark read through another project of the workspace', at('peer project', alert('delivered alert', 'read')), ''),
  post('mark read an alert that does not exist', alert('unknown', 'read'), ''),
  post('mark read an alert id that is not an id', alerts + '/not-an-id/read', ''),
  post('mark read by another workspace', alert('delivered alert', 'read'), '', { as: 'other' }),
  post('retry a delivered alert', alert('delivered alert', 'retry'), ''),
  post('retry a queued alert', alert('queued alert', 'retry'), ''),
  post('retry an alert being delivered', alert('delivering alert', 'retry'), ''),
  post('retry a failed alert', alert('failed alert', 'retry'), ''),
  post('retry a suppressed alert', alert('suppressed alert', 'retry'), '{"x":1}'),
  get('the alerts after these retries', alerts, { shows: true }),
  post('retry an inbox alert', alert('inbox alert', 'retry'), ''),
  post('pause the rule of local-file', state('file rule'), '{"enabled":false}'),
  post('retry a failed alert of a paused rule', alert('second failed alert', 'retry'), ''),
  post('resume the rule of local-file', state('file rule'), '{"enabled":true}'),
  post('retry it once the rule is back', alert('second failed alert', 'retry'), ''),
  post('retry an alert that does not exist', alert('unknown', 'retry'), ''),
  post('retry through another project of the workspace', at('peer project', alert('failed alert', 'retry')), ''),
  post('retry by another workspace', alert('failed alert', 'retry'), '', { as: 'other' }),
  post('retry an alert id that is not an id', alerts + '/not-an-id/retry', ''),
  get('the alerts at the end', alerts, { shows: true }),
];

const operations = [
  ['the channels', 'GET', '/v1/projects/{project}/alert-sinks'],
  ['the rules', 'GET', rules],
  ['a new rule', 'POST', rules, inboxRule],
  ['the state of a rule', 'POST', state('inbox rule'), '{"enabled":true}'],
  ['the alerts', 'GET', alerts],
  ['mark read', 'POST', alert('delivered alert', 'read'), ''],
  ['retry', 'POST', alert('delivered alert', 'retry'), ''],
];
const credentials = [
  ['no credential', null],
  ['an unknown key', 'Bearer made-up-golden-key-that-nobody-has-0003'],
  ['a key of 31 signs', 'Bearer ' + 'k'.repeat(31)],
  ['the key of main after a small bearer', 'bearer <main key>'],
  ['the key of main after two spaces', 'Bearer  <main key>'],
  ['the key of main after another scheme', 'Basic <main key>'],
  ['the key of main with a sign that is not Latin', 'Bearer <main key>é'],
  ['the key of another workspace', 'Bearer <other key>'],
  ['the key of main', 'Bearer <main key>'],
];
const accessSteps = [
  ...operations.flatMap(([operation, method, path, body]) => credentials.map(([credential, header]) => ({
    name: operation + ', ' + credential, method, path, body, header }))),
  { name: 'no credential and a project id that is not an id', method: 'GET', path: '/v1/projects/not-an-id/alerts', header: null },
  { name: 'an unknown key and a bad body', method: 'POST', path: rules, body: '{}', header: 'Bearer made-up-golden-key-that-nobody-has-0003' },
];

function pathOf(context, path) {
  return path.replace(/\{([^}]+)\}/g, (_, label) => {
    if (!(label in context)) throw new Error('No ' + label + ' was made for the routes.');
    return context[label];
  });
}

function headersOf(step) {
  const headers = {};
  let shown = step.header;
  if (step.header === undefined) shown = 'Bearer <' + (step.as ?? 'main') + ' key>';
  if (shown !== null) headers.authorization = shown.replace('<main key>', keys.main).replace('<other key>', keys.other);
  if (step.body !== undefined) headers['content-type'] = step.type ?? 'application/json';
  return { headers, shown };
}

async function ask(base, context, database, step) {
  await database.tick(1000);
  const path = pathOf(context, step.path);
  const { headers, shown } = headersOf(step);
  const once = async () => {
    const response = await fetch(base + path, { method: step.method, headers, body: step.body });
    const text = await response.text();
    let body = text;
    try {
      body = JSON.parse(text);
    } catch {
      // A body that is not JSON is kept as text.
    }
    return { status: response.status, body };
  };
  const answers = await Promise.all(Array.from({ length: step.together ?? 1 }, once));
  if (step.save) context[step.save] = answers[0].body.id;
  const request = { method: step.method, path, authorization: shown, at: database.now() };
  if (step.body !== undefined) Object.assign(request, { contentType: headers['content-type'], body: step.body });
  if (step.together) request.together = step.together;
  return { request, answers };
}

async function storeAlerts(database, context) {
  const { db, schema } = database;
  const run = async (projectId, status = 'failed') => {
    await database.tick(1000);
    const [row] = await db.insert(schema.runs).values({ projectId, providerId: 'rank-evidence', capability: 'rank',
      input: { keyword: 'golden keyword' }, series: 'rank:golden', status, observations: [], completedAt: new Date() }).returning();
    return row.id;
  };
  const stored = async (label, projectId, ruleId, trigger, sinkId, delivery, more = {}) => {
    const runId = await run(projectId);
    await database.tick(1000);
    const [row] = await db.insert(schema.researchAlerts).values({ projectId, ruleId, runId, trigger, sinkId,
      observedAt: new Date(), delivery, ...more }).returning();
    if (label) context[label] = row.id;
    return row.id;
  };
  const project = context.project;
  const fileRule = context['file rule'];
  const deliveredAt = () => new Date();
  await stored('inbox alert', project, context['inbox rule'], 'run-failed', 'inbox', 'delivered', { deliveredAt: deliveredAt() });
  await stored('delivered alert', project, fileRule, 'rank-changed', 'local-file', 'delivered', { attempts: 1, deliveredAt: deliveredAt() });
  await stored('queued alert', project, fileRule, 'rank-changed', 'local-file', 'queued');
  await stored('delivering alert', project, fileRule, 'rank-changed', 'local-file', 'delivering', { attempts: 2,
    lease: '6c1d6a52-3f0e-4a5b-9d1e-00000000eeee', availableAt: new Date(Date.now() + 60_000) });
  await stored('failed alert', project, fileRule, 'rank-changed', 'local-file', 'failed', { attempts: 3 });
  await stored('second failed alert', project, fileRule, 'rank-changed', 'local-file', 'failed', { attempts: 3 });
  await stored('suppressed alert', project, fileRule, 'rank-changed', 'local-file', 'suppressed', { attempts: 1 });
  const [peerRule] = await db.insert(schema.alertRules).values({ projectId: context['peer project'], trigger: 'run-failed',
    sinkId: 'inbox' }).returning();
  await stored('peer alert', context['peer project'], peerRule.id, 'run-failed', 'inbox', 'delivered', { deliveredAt: deliveredAt() });
  const [pagedRule] = await db.insert(schema.alertRules).values({ projectId: context['paged project'], trigger: 'run-failed',
    sinkId: 'inbox' }).returning();
  for (let number = 0; number < 27; number += 1) {
    await stored(undefined, context['paged project'], pagedRule.id, 'run-failed', 'inbox', 'delivered', { deliveredAt: deliveredAt() });
  }
}

async function setUp(database, context, name) {
  const { db, schema } = database;
  if (name === 'a rule for a channel that is no longer installed') {
    const [rule] = await db.insert(schema.alertRules).values({ projectId: context.project, trigger: 'run-failed', sinkId: 'email',
      enabled: false }).returning();
    context['ungranted rule'] = rule.id;
  } else {
    await storeAlerts(database, context);
  }
}

async function makeProjects(database, context, names) {
  const made = [['project', 'main'], ['peer project', 'main'], ['paged project', 'main'], ['other project', 'other']];
  for (const [label, tenant] of made) {
    await database.tick(1000);
    const [row] = await database.db.insert(database.schema.projects).values({ tenant, name: 'Golden ' + label,
      domain: 'example.org', market: 'US', language: 'en' }).returning();
    context[label] = row.id;
    names.name(row.id, '<' + label + '>');
  }
  context['project in capitals'] = context.project.toUpperCase();
  context.unknown = unknownId;
}

// Every step in order; a setup step stores rows and writes no case.
async function walk(base, database, context, names, steps) {
  const lines = [];
  for (const step of steps) {
    if (step.setup) {
      await setUp(database, context, step.setup);
      for (const [label, value] of Object.entries(context)) if (/rule|alert/.test(label)) names.name(value, '<' + label + '>');
      continue;
    }
    const { request, answers } = await ask(base, context, database, step);
    if (step.save) names.name(context[step.save], '<' + step.save + '>');
    const showsNothing = answers.some((answer) => !Array.isArray(answer.body) || !answer.body.length);
    if (step.shows && showsNothing) throw new Error('The route case "' + step.name + '" was made to show rows and shows none.');
    const output = answers.length === 1 ? answers[0] : answers;
    lines.push({ name: step.name, input: [request], output });
  }
  return lines.map((line) => names.mark(line));
}

async function oldApp(tools, folder) {
  const kept = { PINLER_API_KEYS: process.env.PINLER_API_KEYS, PINLER_DATA_DIR: process.env.PINLER_DATA_DIR };
  process.env.PINLER_API_KEYS = JSON.stringify(keys);
  process.env.PINLER_DATA_DIR = 'memory://';
  const restore = () => {
    for (const [key, value] of Object.entries(kept)) {
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    }
  };
  try {
    const { createApp } = await tools.old('apps/api/dist/app.js');
    const { AlertWorker } = await tools.old('apps/api/dist/alert-worker.js');
    tools.oldPackage('apps/api', '@nestjs/common').Logger.overrideLogger(false);
    const app = await createApp();
    await app.listen(0, '127.0.0.1');
    await app.get(AlertWorker).beforeApplicationShutdown();
    return { app, base: (await app.getUrl()).replace('[::1]', '127.0.0.1'), restore, folder };
  } catch (error) {
    restore();
    throw error;
  }
}

export async function routeFiles(tools, database) {
  const folder = await realpath(await mkdtemp(join(tmpdir(), 'g26-routes-')));
  const settings = { PINLER_ALERT_SINK_MODULES: tools.oldPath('packages/plugins/alert-file/index.mjs'),
    PINLER_ALERT_SINK_GRANTS: JSON.stringify({ main: ['local-file'] }), PINLER_ALERT_FILE_DIR: folder };
  try {
    return await withSettings(settings, async () => {
      const { app, base, restore } = await oldApp(tools, folder);
      try {
        await database.setMoment(start);
        const context = {};
        const names = marker();
        await makeProjects(database, context, names);
        const routeLines = await walk(base, database, context, names, [...ruleSteps, ...alertSteps]);
        const accessLines = await walk(base, database, context, names, accessSteps);
        const notes = [
          'The old app ran with operator keys for the workspaces `main` and `other` (`<main key>`, `<other key>`), the inbox, and',
          'local-file granted to `main`; its alert worker was stopped, so nothing changed between two requests but the requests.',
          'Projects, runs and alerts in each state were stored directly; ids the database made are marks such as `<id:3>`, ids of',
          'the setup keep their names. Times are those of the set clock: it stands at ' + start + ', moves one second before',
          'each request and each stored row, and `at` is the moment of the request. Every request body is the JSON text sent.',
        ];
        tools.file('routes.json', caseFile(['apps/api/src/alerts.controller.ts', 'apps/api/src/research.service.ts',
          'apps/api/src/dto.ts', 'apps/api/test/alerts.test.mjs'], notes, routeLines));
        tools.file('routes-access.json', caseFile(['apps/api/src/access.ts', 'apps/api/src/alerts.controller.ts'], [
          ...notes, 'Each operation is asked with each credential, after the cases of routes.json, in this order.',
        ], accessLines));
        return { routes: routeLines.length, 'routes-access': accessLines.length };
      } finally {
        await app.close();
        restore();
      }
    });
  } finally {
    await rm(folder, { recursive: true, force: true });
  }
}
