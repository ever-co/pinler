// SPDX-License-Identifier: Apache-2.0
// The old API, started in this process over a database of lane G27 on the shared test server, for the golden files of
// audits and reports (spec 027). The old code migrates the database itself; the background workers are stopped before
// the first request, so a run stored by a case is never picked up.
//
// Two clocks stand still where a case puts them. PostgreSQL: a function `now()` in the schema `g27clock`, found before
// the one of `pg_catalog` through the search path of the database, answers `g27clock.moment`; column defaults made by
// the old migrations use it too. JavaScript: each request runs inside the frame's `during`, so `new Date()` and
// `Date.now()` of the old handlers give the same moment. The old SQL text is not changed.
import { createHash } from 'node:crypto';
import { createRequire } from 'node:module';

const testServer = process.env.PINLER_TEST_DATABASE_URL ?? 'postgres://postgres:postgres@127.0.0.1:55418/postgres';
export const firstMoment = '2026-06-15T12:00:00.000Z';

// Keys of the made-up workspaces, by workspace name. Each is 64 printable characters, as the old guard wants.
export const operatorKeys = {
  alpha: 'alpha-made-up-operator-key-of-the-golden-files-of-spec-027-00001',
  beta: 'beta-made-up-operator-key-of-the-golden-files-of-spec-027-000002',
  north: 'north-made-up-operator-key-of-the-golden-files-of-spec-027-00003',
  south: 'south-made-up-operator-key-of-the-golden-files-of-spec-027-00004',
  other: 'other-made-up-operator-key-of-the-golden-files-of-spec-027-00005',
};

// A fixed id per scope and label, so every run of the generator writes the same rows.
export function idFor(scope, label) {
  const hex = createHash('sha256').update('g27\u0000' + scope + '\u0000' + label).digest('hex');
  const variant = ((parseInt(hex[16], 16) & 3) | 8).toString(16);
  return [hex.slice(0, 8), hex.slice(8, 12), '4' + hex.slice(13, 16), variant + hex.slice(17, 20), hex.slice(20, 32)].join('-');
}

function databaseUrl(name) {
  const url = new URL(testServer);
  url.pathname = '/' + name;
  return url.href;
}

const clockSql = [
  'create schema g27clock',
  'create table g27clock.moment (at timestamptz not null)',
  "insert into g27clock.moment values ('" + firstMoment + "')",
  'create function g27clock.now() returns timestamptz language sql stable as $$ select at from g27clock.moment $$',
];

// Only the settings a case names, and none of this process.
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

// The server version the files were written with. Another one may order text or print numbers otherwise.
export const serverVersion = '18.7';

async function makeDatabase(pg, name) {
  const admin = new pg.Client({ connectionString: testServer });
  await admin.connect();
  const { rows } = await admin.query('show server_version');
  if (rows[0].server_version !== serverVersion) {
    await admin.end();
    throw new Error('The golden files of spec 027 are written with PostgreSQL ' + serverVersion + ', this server is ' +
      rows[0].server_version + '.');
  }
  await admin.query('create database ' + name + " template template0 locale 'C' encoding 'UTF8'");
  const setup = new pg.Client({ connectionString: databaseUrl(name) });
  await setup.connect();
  for (const statement of clockSql) await setup.query(statement);
  await setup.query('alter database ' + name + ' set search_path = public, g27clock, pg_catalog');
  // The old tests ran over PGlite, whose time zone is UTC; this server's own zone would print `recordedAt` otherwise.
  await setup.query("alter database " + name + " set timezone to 'UTC'");
  await setup.end();
  return admin;
}

async function stopWorkers(app, old) {
  const { ResearchWorker } = await old('apps/api/dist/worker.service.js');
  const { AlertWorker } = await old('apps/api/dist/alert-worker.js');
  await app.get(ResearchWorker).beforeApplicationShutdown();
  await app.get(AlertWorker).beforeApplicationShutdown();
}

// Starts the old app. `settings` are environment settings beside the database and the operator keys.
export async function startOldApp(tools, { label, settings = {}, keys: extraKeys = {} }) {
  const keys = { ...operatorKeys, ...extraKeys };
  const require = createRequire(tools.oldPath('apps/api/package.json'));
  const pg = require('pg');
  const name = 'g27_' + label + '_' + process.pid + '_' + Date.now().toString(36);
  const admin = await makeDatabase(pg, name);
  const restore = settingsOf({ DATABASE_URL: databaseUrl(name), PINLER_API_KEYS: JSON.stringify(keys),
    PINLER_METERED_RUN_LIMITS: '{"*":0}', ...settings });
  let app;
  let raw;
  try {
    tools.oldPackage('apps/api', '@nestjs/common').Logger.overrideLogger(['error', 'warn']);
    const { createApp } = await tools.old('apps/api/dist/app.js');
    app = await createApp();
    await app.init();
    await stopWorkers(app, tools.old);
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
    await raw.query('update g27clock.moment set at = $1::timestamptz', [moment]);
  }

  // One request as a client sends it. `as` names the operator key, `authorization` replaces the header, `bodyText` is a
  // body sent as written, so a number such as `3.0` reaches the old code in its written form.
  async function request({ method = 'GET', path, query, as, authorization, body, bodyText, headers = {} }) {
    const auth = authorization ?? (as ? 'Bearer ' + keys[as] : undefined);
    const payload = bodyText ?? (body === undefined ? undefined : JSON.stringify(body));
    const sent = { 'content-type': 'application/json', ...(auth === undefined ? {} : { authorization: auth }), ...headers };
    const address = origin + path + (query ? '?' + query : '');
    const send = () => fetch(address, { method, headers: sent, body: payload });
    const response = await tools.during({ moment }, send);
    const text = await response.text();
    return { status: response.status, cache: response.headers.get('cache-control'), body: text ? JSON.parse(text) : null };
  }

  async function close() {
    await raw.end();
    await app.close();
    restore();
    await admin.query('drop database if exists ' + name + ' with (force)');
    await admin.end();
  }

  return { app, raw, request, setMoment, close, moment: () => moment };
}

const runColumns = ['id', 'project_id', 'provider_id', 'capability', 'input', 'series', 'status', 'observations',
  'recommendations', 'created_at'];

// A run as the old table keeps it. `inputText` keeps a number such as `2.0` in its written form.
export async function insertRun(raw, run) {
  const values = [run.id, run.projectId, run.providerId ?? 'page-audit', run.capability ?? 'audit',
    run.inputText ?? JSON.stringify(run.input ?? {}), run.series ?? 'recorded', run.status ?? 'completed',
    JSON.stringify(run.observations ?? []), JSON.stringify(run.recommendations ?? []), run.createdAt];
  const placeholders = runColumns.map((column, index) => {
    const isJson = ['input', 'observations', 'recommendations'].includes(column);
    return '$' + (index + 1) + (isJson ? '::jsonb' : '');
  });
  await raw.query('insert into research_runs (' + runColumns.join(', ') + ') values (' + placeholders.join(', ') + ')', values);
}

export async function insertProject(raw, project) {
  await raw.query('insert into projects (id, tenant, name, domain, market, language, created_at) values ($1, $2, $3, $4, $5, $6, $7)',
    [project.id, project.tenant, project.name, project.domain, project.market ?? 'US', project.language ?? 'en',
      project.createdAt ?? '2026-01-01T00:00:00Z']);
}

// Runs `act` while `performance.now()` stands, so the page audit writes the same `elapsedMs` (0) in every run of the
// generator and none of its duration limits is reached.
export async function withStandingTimer(act) {
  const { now } = performance;
  performance.now = () => 0;
  try {
    return await act();
  } finally {
    performance.now = now;
  }
}

// The old answer of a refusal: its status and sentence, as the old server writes them.
export function refusalOf(error) {
  if (typeof error?.getStatus !== 'function') throw error;
  const response = error.getResponse();
  const message = typeof response === 'string' ? response : response.message;
  return { status: error.getStatus(), message };
}
