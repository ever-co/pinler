// SPDX-License-Identifier: Apache-2.0
// The old API, started in this process over a database of lane G30 on the shared test server, for the recorded answers
// of mentions (spec 030). The old code migrates the database itself. Every background timer is stopped before the first
// request; the research queue is worked only when a world asks for it, so nothing runs that a case did not start.
//
// The database stands still and counts. A schema `g30bench`, found before `pg_catalog` through the search path of the
// database, holds `now()`, which answers the moment a case set, and `gen_random_uuid()`, which answers ids in order
// (00000000-0000-4000-8000-000000000001, then ...02). Column defaults made by the old migrations use both. In
// JavaScript each request runs inside the frame's `during`, so `new Date()` of the old handlers gives the same moment and
// the pages the old code reads are made-up ones. The old SQL text is not changed.
import { createRequire } from 'node:module';

const testServer = process.env.PINLER_TEST_DATABASE_URL ?? 'postgres://postgres:postgres@127.0.0.1:55418/postgres';
// The server version the files were written with. Another one may order text or print numbers otherwise.
export const serverVersion = '18.7';
export const firstMoment = '2026-06-15T12:00:00.000Z';
// The old reader asks this origin for every page, with the path and query of the page's own address.
export const pageOrigin = 'http://pages.test';
const realFetch = globalThis.fetch;

// Made-up keys of 64 printable characters, as the old guard wants.
export const operatorKeys = {
  alpha: 'alpha-made-up-operator-key-of-the-golden-files-of-spec-030-00001',
  beta: 'beta-made-up-operator-key-of-the-golden-files-of-spec-030-000002',
};
const demoSecret = 'made-up-demo-secret-of-the-golden-files-of-spec-030';
// 32 made-up bytes, as the old vault wants them.
const credentialsSecret = Buffer.from('made-up 32 bytes of spec 030 key').toString('base64url');

// The timers the old app starts at boot, each stopped by its own shutdown hook.
const timers = [
  ['apps/api/dist/worker.service.js', 'ResearchWorker'], ['apps/api/dist/alert-worker.js', 'AlertWorker'],
  ['apps/api/dist/anonymous-workspaces.js', 'AnonymousWorkspaces'], ['apps/api/dist/content-cms-sync.js', 'ContentCmsPublisher'],
  ['apps/api/dist/content-delivery.service.js', 'ContentDeliverer'], ['apps/api/dist/content-index-checks.service.js', 'ContentIndexInspector'],
  ['apps/api/dist/content-indexing.service.js', 'ContentIndexer'], ['apps/api/dist/content-link-schedule.js', 'ContentLinkScheduler'],
  ['apps/api/dist/content-repository-sync.js', 'ContentRepositoryPublisher'], ['apps/api/dist/content-tool-writing.service.js', 'ContentToolWriter'],
  ['apps/api/dist/content-writing.service.js', 'ContentWriter'], ['apps/api/dist/demo-workspaces.service.js', 'DemoWorkspaces'],
  ['apps/api/dist/pitches.service.js', 'PitchWriter'], ['apps/api/dist/placement-tracker.js', 'PlacementTracker'],
  ['apps/api/dist/submission-tracker.js', 'SubmissionTracker'],
];

const benchSql = [
  'create schema g30bench',
  'create table g30bench.moment (at timestamptz not null)',
  "insert into g30bench.moment values ('" + firstMoment + "')",
  'create function g30bench.now() returns timestamptz language sql stable as $$ select at from g30bench.moment $$',
  'create sequence g30bench.ids',
  "create function g30bench.gen_random_uuid() returns uuid language sql volatile as $$ select ('00000000-0000-4000-8000-' "
    + "|| lpad(to_hex(nextval('g30bench.ids')), 12, '0'))::uuid $$",
];

function databaseUrl(name) {
  const url = new URL(testServer);
  url.pathname = '/' + name;
  return url.href;
}

// Only the settings a world names, and none of this process.
function settingsOf(settings) {
  const kept = { ...process.env };
  for (const name of Object.keys(process.env)) {
    if (name.startsWith('PINLER_') || name === 'DATABASE_URL') delete process.env[name];
  }
  Object.assign(process.env, { NODE_ENV: 'test' }, settings);
  return function restore() {
    for (const name of Object.keys(process.env)) delete process.env[name];
    Object.assign(process.env, kept);
  };
}

async function makeDatabase(pg, name) {
  const admin = new pg.Client({ connectionString: testServer });
  await admin.connect();
  const { rows } = await admin.query('show server_version');
  if (rows[0].server_version !== serverVersion) {
    await admin.end();
    throw new Error('The recorded answers of spec 030 are written with PostgreSQL ' + serverVersion + ', this server is '
      + rows[0].server_version + '.');
  }
  await admin.query('create database ' + name + " template template0 locale 'C' encoding 'UTF8'");
  const setup = new pg.Client({ connectionString: databaseUrl(name) });
  await setup.connect();
  for (const statement of benchSql) await setup.query(statement);
  await setup.query('alter database ' + name + ' set search_path = public, g30bench, pg_catalog');
  await setup.end();
  return admin;
}

async function stopTimers(app, old) {
  for (const [file, name] of timers) {
    const module = await old(file);
    await app.get(module[name]).beforeApplicationShutdown();
  }
}

// Pages by the address the old reader asks for. Two pages with one path would answer for each other, so that stops here.
function pagesOf(exchanges) {
  const pages = {};
  for (const { request, answer } of exchanges) {
    const page = new URL(request.url);
    const address = pageOrigin + page.pathname + page.search;
    if (pages[address]) throw new Error('Two made-up pages share the path of ' + request.url + '.');
    pages[address] = { status: answer.status ?? 200, headers: answer.headers, body: answer.text ?? '' };
  }
  return pages;
}

// Starts the old app. `demo` turns the demo on, `pages` are the made-up pages in the form of the stand-in's exchanges.
export async function startOldApp(tools, { label, demo = false, pages = [] }) {
  const require = createRequire(tools.oldPath('apps/api/package.json'));
  const pg = require('pg');
  const name = 'g30_' + label + '_' + process.pid + '_' + Date.now().toString(36);
  const admin = await makeDatabase(pg, name);
  const settings = { DATABASE_URL: databaseUrl(name), PINLER_API_KEYS: JSON.stringify(operatorKeys),
    PINLER_CREDENTIALS_SECRET: credentialsSecret, PINLER_LISTING_FETCH_ORIGIN: pageOrigin };
  if (demo) Object.assign(settings, { PINLER_DEMO: 'true', PINLER_DEMO_SECRET: demoSecret });
  const restore = settingsOf(settings);
  const web = pagesOf(pages);
  let app;
  let raw;
  try {
    tools.oldPackage('apps/api', '@nestjs/common').Logger.overrideLogger(['error']);
    const { createApp } = await tools.old('apps/api/dist/app.js');
    app = await tools.during({ moment: firstMoment, pages: web }, async () => {
      const made = await createApp();
      await made.init();
      await stopTimers(made, tools.old);
      return made;
    });
    await app.listen(0, '127.0.0.1');
    raw = new pg.Client({ connectionString: databaseUrl(name) });
    await raw.connect();
  } catch (error) {
    if (app) await app.close();
    restore();
    await admin.query('drop database if exists ' + name + ' with (force)');
    await admin.end();
    throw error;
  }
  const origin = await app.getUrl();
  let moment = firstMoment;

  async function setMoment(at) {
    moment = new Date(at).toISOString();
    await raw.query('update g30bench.moment set at = $1::timestamptz', [moment]);
  }

  // One request as a client sends it. `as` names the key, `authorization` replaces the header, `bodyText` is a body sent
  // as written.
  async function request({ method = 'GET', path, query, as, authorization, body, bodyText }) {
    const auth = authorization ?? (as ? 'Bearer ' + operatorKeys[as] : undefined);
    const payload = bodyText ?? (body === undefined ? undefined : JSON.stringify(body));
    const headers = { 'content-type': 'application/json' };
    if (auth !== undefined) headers.authorization = auth;
    const address = origin + path + (query ? '?' + query : '');
    const send = async () => {
      const response = await realFetch(address, { method, headers, body: payload });
      return { status: response.status, text: await response.text() };
    };
    const { status, text } = await tools.during({ moment, pages: web }, send);
    return { status, body: text ? JSON.parse(text) : null };
  }

  // Works the research queue once, the way the old worker does on its timer.
  async function workQueue() {
    const { ResearchWorker } = await tools.old('apps/api/dist/worker.service.js');
    const worker = app.get(ResearchWorker);
    await tools.during({ moment, pages: web }, () => worker.tick());
  }

  // The old service itself, for what two requests at once do.
  async function service(file, name) {
    const module = await tools.old(file);
    return app.get(module[name]);
  }

  async function close() {
    await raw.end();
    await app.close();
    restore();
    await admin.query('drop database if exists ' + name + ' with (force)');
    await admin.end();
  }

  return { request, setMoment, workQueue, service, close, raw, during: (act) => tools.during({ moment, pages: web }, act) };
}

// Ids the bench database made, in the order a file first shows them: `<id:1>`, `<id:2>`. Other ids stay as written.
export function idMarks() {
  const marks = new Map();
  const made = /00000000-0000-4000-8000-[0-9a-f]{12}/g;
  const mark = (text) => text.replace(made, (id) => {
    if (!marks.has(id)) marks.set(id, '<id:' + (marks.size + 1) + '>');
    return marks.get(id);
  });
  return (value) => JSON.parse(mark(JSON.stringify(value)));
}
